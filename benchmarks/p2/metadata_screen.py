#!/usr/bin/env python3
"""Paired immutable metadata-sidecar screen, not a full database benchmark.
Compare native Vortex predicate pushdown against indexed SQLite and Arrow.
Every result is checked against a Python oracle on the original packed source.
"""
import argparse
import hashlib
import heapq
import json
import pathlib
import sqlite3
import time
import statistics
import pyarrow as pa
import pyarrow.compute as pc
import vortex as vx
import vortex.expr as ve
from screen import META, SCHEMA, batches, packed_rows, Arrow, Vortex, file_bytes

COLS=["id","year","white_elo","black_elo","eco","result","white","black","event","site"]
SC=pa.schema([SCHEMA.field(c) for c in META])
SORTS={"year":"year IS NULL,year DESC,id","elo":"white_elo IS NULL,white_elo DESC,id"}
def key(r,sort):
    v=r["year" if sort=="year" else "white_elo"]
    return (v is None,-(v or 0),r["id"])

def predicate(q,r):
    for col,op,val in q:
        x=r[col]
        if op=="either":
            if val not in (r["white"],r["black"]):return False
        elif x is None:return False
        elif op=="ge" and x<val:return False
        elif op=="le" and x>val:return False
        elif op=="eq" and x!=val:return False
        elif op=="prefix" and not x.startswith(val):return False
        elif op=="contains" and val not in x:return False
    return True

def sql_pred(q):
    sql=[];args=[]
    for col,op,val in q:
        assert col in COLS
        if op=="either":
            sql.append("(white=? OR black=?)");args.extend([val,val])
        elif op=="prefix":
            # UTF-8/BINARY ordering preserves Unicode scalar ordering.
            # Turn prefix into a range so the optimizer can use the index.
            high=None
            for i in range(len(val)-1,-1,-1):
                cp=ord(val[i])
                if cp<0x10ffff:
                    cp+=1
                    if cp==0xd800:cp=0xe000
                    high=val[:i]+chr(cp);break
            if not val:sql.append(f"{col} IS NOT NULL")
            elif high is None:sql.append(f"{col}>=?");args.append(val)
            else:sql.append(f"({col}>=? AND {col}<?)");args.extend([val,high])
        elif op=="contains":
            sql.append(f"instr({col},?)>0");args.append(val)
        else:
            sql.append(col+{"ge":">=","le":"<=","eq":"="}[op]+"?");args.append(val)
    return " AND ".join(sql) or "1",args

def vx_pred(q):
    # Only push supported exact/numeric clauses. Text prefix/substring are
    # independently checked on the surviving rows, with identical semantics.
    expr=None
    residual=[]
    for col,op,val in q:
        c=ve.column(col)
        literal=ve.literal(vx.uint(16) if col in ("year","white_elo","black_elo") else vx.utf8(),val)
        if op=="either":x=(ve.column("white")==literal)|(ve.column("black")==literal)
        elif op=="ge":x=c>=literal
        elif op=="le":x=c<=literal
        elif op=="eq":x=c==literal
        else:residual.append((col,op,val));continue
        expr=x if expr is None else expr & x
    return expr,residual

def arrow_rows(reader,q,sort):
    cols=set([col for col,_,_ in q]+["id","year" if sort=="year" else "white_elo"])
    if any(op=="either" for _,op,_ in q):cols.update(["white","black"])
    cols=[c for c in META if c in cols]
    for batch in reader.scan(cols):
        mask=pa.array([True]*len(batch))
        for col,op,val in q:
            a=batch.column(batch.schema.get_field_index(col))
            if op=="either":
                b=batch.column(batch.schema.get_field_index("black"))
                cond=pc.or_kleene(pc.equal(a,val),pc.equal(b,val))
            elif op=="prefix":cond=pc.starts_with(a,val)
            elif op=="contains":cond=pc.match_substring(a,val)
            else:cond={"ge":pc.greater_equal,"le":pc.less_equal,"eq":pc.equal}[op](a,val)
            mask=pc.and_kleene(mask,cond)
        yield batch.select(["id","year" if sort=="year" else "white_elo"]).filter(mask)

def vortex_rows(f,q,sort):
    expr,residual=vx_pred(q)
    sortcol="year" if sort=="year" else "white_elo"
    cols=[c for c in META if c in {"id",sortcol,*[r[0] for r in residual]}]
    for batch in f.to_arrow(cols,expr=expr):
        if residual:
            mask=pa.array([True]*len(batch))
            for col,op,val in residual:
                a=batch.column(batch.schema.get_field_index(col))
                if a.type!=pa.string():a=pc.cast(a,pa.string())
                cond=pc.starts_with(a,val) if op=="prefix" else pc.match_substring(a,val)
                mask=pc.and_kleene(mask,cond)
            # Only filter the projected numeric columns: Arrow's string_view
            # take kernel does not support every index type.
            yield batch.select(["id",sortcol]).filter(mask)
        else:
            yield batch.select(["id",sortcol])

def page(rows,sort,offset,limit=50):
    rows.sort(key=lambda r:key(r,sort))
    return len(rows),[r["id"] for r in rows[offset:offset+limit]]

def arrow_page(batches,sort,offset,limit=50):
    batches=list(batches)
    if not batches:return 0,[]
    t=pa.Table.from_batches(batches)
    col="year" if sort=="year" else "white_elo"
    ix=pc.sort_indices(t,sort_keys=[(col,"descending"),("id","ascending")],null_placement="at_end")
    return len(t),pc.take(t["id"],ix.slice(offset,limit)).to_pylist()

def bounded_page(batches,sort,offset,limit=50,chunk_rows=65536):
    """Select a bounded exact rank window, not a full-table sort.
    Keep at most k + chunk_rows projected numeric rows, and count all
    surviving rows independently. Fill null with zero and use a separate
    missing bit to retain unknown-last, ID-tiebroken semantics.
    """
    k=offset+limit
    col="year" if sort=="year" else "white_elo"
    keys=[("missing","ascending"),("rank","descending"),("id","ascending")]
    top=None
    pending=[];n_pending=0;total=0
    def reduce(parts,previous):
        t=pa.Table.from_batches(parts)
        v=t[col]
        t=pa.table({"id":t["id"],"missing":pc.cast(pc.is_null(v),pa.uint8()),"rank":pc.fill_null(v,pa.scalar(0,type=v.type))})
        if previous is not None:t=pa.concat_tables([previous,t])
        ix=pc.select_k_unstable(t,k=min(k,len(t)),sort_keys=keys)
        return t.take(ix)
    for batch in batches:
        total+=len(batch)
        start=0
        while start<len(batch):
            n=min(chunk_rows-n_pending,len(batch)-start)
            pending.append(batch.slice(start,n))
            n_pending+=n;start+=n
            if n_pending==chunk_rows:
                top=reduce(pending,top);pending=[];n_pending=0
    if pending:top=reduce(pending,top)
    if top is None:return total,[]
    ix=pc.sort_indices(top,sort_keys=keys)
    return total,pc.take(top["id"],ix.slice(offset,limit)).to_pylist()

def oracle_page(source,q,sort,offset,limit=50):
    # A bounded independent Python oracle. No materialized list of millions
    # of dicts; nsmallest uses only O(offset + limit) retained entries.
    total=0
    sortcol="year" if sort=="year" else "white_elo"
    def rows():
        nonlocal total
        for r in packed_rows(source):
            if predicate(q,r):
                total+=1
                yield {"id":r["id"],sortcol:r[sortcol]}
    top=heapq.nsmallest(offset+limit,rows(),key=lambda r:key(r,sort))
    return total,[r["id"] for r in top[offset:offset+limit]]

def sqlite_page(conn,q,sort,offset):
    where,args=sql_pred(q)
    total=conn.execute("SELECT count(*) FROM metadata"+(" WHERE "+where if q else ""),args).fetchone()[0]
    ids=[r[0] for r in conn.execute("SELECT id FROM metadata WHERE "+where+" ORDER BY "+SORTS[sort]+" LIMIT 50 OFFSET ?",[*args,offset])]
    return total,ids

def timed(fn):
    t=time.perf_counter_ns();r=fn();return time.perf_counter_ns()-t,r

def main():
    p=argparse.ArgumentParser();p.add_argument("source",type=pathlib.Path);p.add_argument("out",type=pathlib.Path);a=p.parse_args()
    a.out.mkdir()
    db=a.out/"metadata.sqlite"
    c=sqlite3.connect(db)
    c.execute("PRAGMA synchronous=FULL")
    c.execute("CREATE TABLE metadata(id INTEGER PRIMARY KEY,white TEXT,black TEXT,event TEXT,site TEXT,year INTEGER,white_elo INTEGER,black_elo INTEGER,eco TEXT,result TEXT)")
    # Scope: approved fixture source IDs fit SQLite signed integers.
    def import_sqlite():
        c.executemany("INSERT INTO metadata VALUES ("+",".join("?" for _ in META)+")",([r[k] for k in META] for r in packed_rows(a.source)))
        c.commit()
    build_sql,_=timed(import_sqlite)
    def create_indexes():
        c.executescript("""
          CREATE INDEX by_year ON metadata(year IS NULL,year DESC,id);
          CREATE INDEX by_elo ON metadata(white_elo IS NULL,white_elo DESC,id);
          CREATE INDEX by_white ON metadata(white);
          CREATE INDEX by_black ON metadata(black);
          CREATE INDEX by_event ON metadata(event);
          CREATE INDEX by_site ON metadata(site);
          CREATE INDEX by_complex ON metadata(result,year,white_elo,black_elo,eco);
          ANALYZE;
          VACUUM;
        """)
    index_ns,_=timed(create_indexes)
    c.close()
    c=sqlite3.connect(db.resolve().as_uri()+"?mode=ro&immutable=1",uri=True)
    c.execute("PRAGMA query_only=ON");c.execute("PRAGMA cache_size=-32768")
    try:c.execute("DELETE FROM metadata");raise AssertionError("write permitted")
    except sqlite3.OperationalError:pass
    ap=a.out/"metadata.arrow";vp=a.out/"metadata.vortex"
    def write_arrow():
        with pa.OSFile(str(ap),"wb") as sink:
            with pa.ipc.new_file(sink,SC) as f:
                for b in batches(a.source):f.write_batch(b.select(META))
    def write_vortex():
        vx.io.write(pa.RecordBatchReader.from_batches(SC,(b.select(META) for b in batches(a.source))),str(vp))
    arrow_ns,_=timed(write_arrow);vortex_ns,_=timed(write_vortex)
    ar=Arrow(ap,META);vr=vx.open(str(vp))
    base=[("year","ge",1980),("white_elo","ge",1800),("black_elo","ge",1800)]
    first=next(r for r in packed_rows(a.source) if r["white"] and r["site"] and r["event"] and predicate(base,r))
    strong=[("year","ge",2015),("year","le",2025),("white_elo","ge",2500),("black_elo","ge",2500),("eco","prefix","b"),("result","eq","BlackWin")]
    queries=[
        ("all-first",[],"year",0),("all-deep",[],"year",4950),
        ("medium",base,"elo",0),("medium-deep",base,"elo",4950),
        ("complex",strong,"elo",0),
        ("player-site",base+[("white","either",first["white"]),("site","eq",first["site"])],"year",0),
        ("text",base+[("white","prefix",first["white"][:3]),("event","contains",first["event"][:4])],"year",0),
        ("zero",base+[("event","eq","missing event")],"year",0),
    ]
    report={"scope":"metadata-only sidecars; same projection; SQLite indexed prefix ranges, Vortex native numeric/equality pushdown + residual text; Arrow projected scan; full-sort and bounded exact top-k; exact total and ordered page, offset rather than cursor; warm cache","versions":{"sqlite":sqlite3.sqlite_version},"bytes":{"sqlite":file_bytes(db),"arrow":file_bytes(ap),"vortex":file_bytes(vp)},"build_ns":{"sqlite":build_sql,"sqlite_index_vacuum":index_ns,"arrow":arrow_ns,"vortex":vortex_ns},"queries":{}}
    def save():(a.out/"report.json").write_text(json.dumps(report,indent=2))
    for name,q,sort,offset in queries:
        sortcol="year" if sort=="year" else "white_elo"
        expected=oracle_page(a.source,q,sort,offset)
        entry=report["queries"][name]={"predicate":q,"sort":sort,"offset":offset,"exact_total":expected[0],"page_sha256":hashlib.sha256(json.dumps(expected).encode()).hexdigest(),"samples_ns":{}}
        where,args=sql_pred(q)
        entry["sqlite_plan"]=c.execute("EXPLAIN QUERY PLAN SELECT id FROM metadata WHERE "+where+" ORDER BY "+SORTS[sort]+" LIMIT 50 OFFSET ?",[*args,offset]).fetchall()
        funcs={"sqlite":lambda:sqlite_page(c,q,sort,offset),"arrow":lambda:arrow_page(arrow_rows(ar,q,sort),sort,offset),"vortex":lambda:arrow_page(vortex_rows(vr,q,sort),sort,offset),"arrow-topk":lambda:bounded_page(arrow_rows(ar,q,sort),sort,offset),"vortex-topk":lambda:bounded_page(vortex_rows(vr,q,sort),sort,offset)}
        save()
        for k,f in funcs.items():assert f()==expected,(name,k,"warm-up mismatch")
        for rep in range(5):
            order=list(funcs)
            if rep%2:order.reverse()
            for k in order:
                ns,actual=timed(funcs[k]);assert actual==expected,(name,k,"mismatch")
                entry["samples_ns"].setdefault(k,[]).append(ns)
        entry["median_ns"]={k:statistics.median(v) for k,v in entry["samples_ns"].items()}
        save()
    ar.close();c.close();save()
if __name__=="__main__":main()
