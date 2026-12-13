#!/usr/bin/env python3
"""Externally sort a streaming oracle, retaining only page windows and digests.
Scratch SQLite is solely a sorting utility, never a measured storage candidate.
"""
import hashlib,json,pathlib,shutil,sqlite3,subprocess,sys,tempfile
def encoded(value):
    return json.dumps(value,sort_keys=True,separators=(",",":"),allow_nan=False).encode()
def sha(value):
    return hashlib.sha256(encoded(value)).hexdigest()
def file_sha(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def known_rating(fact):
    # ChessDB Fact<u32> uses externally tagged serde values. Match the
    # independent Rust oracle: zero and non-value facts have no rating.
    if isinstance(fact,str) and fact in ("Missing","Undecodable","Unsupported"):
        return None
    if type(fact) is dict and set(fact)=={"Value"}:
        value=fact["Value"]
        if type(value) is int and 0<=value<2**32:
            return value or None
    raise ValueError("invalid rating fact")
def sort_key(row,sort):
    h=row["header"];gid=h["id"]
    if type(gid) is not int or not 0<gid<2**64:raise ValueError("invalid row id")
    if sort=="Id":value=0
    elif sort in ("YearAscending","YearDescending"):value=h["date"]["year"]
    elif sort=="WhiteEloDescending":value=known_rating(h["white_elo"])
    else:raise ValueError("unsupported sort")
    rank=0 if value is None else (-value if sort.endswith("Descending") else value)
    return int(value is None),rank,gid.to_bytes(8,"big")
def finish(db,case,total,opening):
    offset=max(1,(total-1)//2//50)*50 if total>50 else None
    count=db.execute("select count(*) from rows").fetchone()[0]
    if count!=total:raise ValueError("oracle emitted count mismatch")
    h=hashlib.sha256()
    h.update(b'{"exact_total":'+encoded(total)+b',"opening":'+encoded(opening)+b',"rows":[')
    first=[];deep=[]
    for i,(payload,) in enumerate(db.execute("select payload from rows order by missing,rank,id")):
        if i:h.update(b",")
        h.update(payload)
        if i<50:first.append(json.loads(payload))
        if offset is not None and offset<=i<offset+50:deep.append(json.loads(payload))
    h.update(b"]}")
    full=h.hexdigest()
    timed={"full-query":full,"first-page":sha({"rows":first,"has_next":total>50}),
           "first-page-total":sha({"rows":first,"has_next":total>50,"exact_total":total})}
    if offset is not None:timed["deep-page"]=sha({"rows":deep,"has_next":offset+50<total})
    if opening is not None:timed["aggregate"]=sha(opening)
    case.update({"exact_total":total,"deep_offset":offset,"expected_result_sha256":full,"timed_result_sha256":timed})
    return case
def consume(lines,scratch):
    cases=[];db=None;case=None
    try:
        for line in lines:
            event=json.loads(line);kind=event.pop("event")
            if kind=="retrieval":
                if db is not None:raise ValueError("retrieval inside query")
                result=event.pop("result");digest=sha(result)
                event.update({"expected_result_sha256":digest,"timed_result_sha256":{"retrieval":digest}})
                cases.append(event)
            elif kind=="begin":
                if db is not None:raise ValueError("nested query")
                case=event
                db=sqlite3.connect(scratch)
                db.executescript("pragma journal_mode=OFF; pragma synchronous=OFF; pragma cache_size=-16384; create table rows(missing integer,rank integer,id blob,payload blob,primary key(missing,rank,id)) without rowid;")
                db.execute("begin")
            elif kind=="row":
                if db is None:raise ValueError("row outside query")
                row=event["row"];key=sort_key(row,case["query"]["sort"])
                db.execute("insert into rows values(?,?,?,?)",(*key,encoded(row)))
            elif kind=="end":
                if db is None:raise ValueError("end outside query")
                db.commit()
                cases.append(finish(db,case,event["exact_total"],event["opening"]))
                db.close();db=None;pathlib.Path(scratch).unlink();case=None
            else:raise ValueError("unknown oracle event")
        if db is not None:raise ValueError("incomplete query")
        return cases
    finally:
        if db is not None:db.close()
def main():
    if len(sys.argv) not in (4,5):raise SystemExit("usage: build-streaming-plan.py EXE CORPUS_DIR DEST [comma-separated-query-cases]")
    exe,corpus_dir,dest=sys.argv[1:4]
    selected=sys.argv[4].split(",") if len(sys.argv)==5 else None
    if selected is not None and (not all(selected) or len(set(selected))!=len(selected)):raise SystemExit("invalid case subset")
    root=pathlib.Path(corpus_dir);identity=json.loads((root/"identity.json").read_text())
    source=root/"games.jsonl";count=identity["record_count"]
    if file_sha(source)!=identity["canonical_sha256"]:raise SystemExit("canonical hash mismatch")
    # Estimate worst single result spool, not every query at once.
    if shutil.disk_usage(root).free<max(256*1024**2,count*2048):
        raise SystemExit("insufficient scratch for external oracle sort")
    with tempfile.TemporaryDirectory(dir=root,prefix="oracle-sort-") as tmp:
        with subprocess.Popen([exe,str(source),str(count)]+([",".join(selected)] if selected is not None else []),stdout=subprocess.PIPE,text=True,encoding="utf-8") as proc:
            try:cases=consume(proc.stdout,pathlib.Path(tmp)/"rows.sqlite")
            except BaseException:
                proc.kill();raise
            if proc.wait():raise SystemExit("streaming oracle failed")
    found={c["id"] for c in cases}
    if len(found)!=len(cases) or (selected is None and len(cases)<15):raise SystemExit("incomplete or duplicate workload plan")
    if selected is not None and found!=set(selected)|{"header-random","game-random"}:raise SystemExit("selected workload plan differs")
    plan={"version":1,"contract_version":1,"seed":20261203,"canonical_sha256":identity["canonical_sha256"],
          "projection":identity["projection"],"record_count":count,"cases":cases}
    # Match the in-memory generator's key ordering so the plan SHA is stable.
    keys=["deep_offset","exact_total","id","ids","kind","page_sizes","query","expected_result_sha256","timed_result_sha256"]
    plan["cases"]=[{k:c[k] for k in keys if k in c} for c in cases]
    pathlib.Path(dest).write_text(json.dumps(plan,indent=2,ensure_ascii=True)+"\n")
if __name__=="__main__":main()
