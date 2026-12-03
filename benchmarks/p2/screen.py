#!/usr/bin/env python3
"""First-stage physical/API screen. No ranking against native Rust or SQLite.
Reads the original Rust-produced packed control and preserves exact binary words.
All candidates receive identical Arrow batches; projection/filter logic is shared.
"""
import argparse, hashlib, importlib.metadata, json, os, pathlib, platform, random, resource, struct, time
import pyarrow as pa
import pyarrow.compute as pc
import vortex as vx

BATCH = 4096
SCHEMA = pa.schema([
    ("id", pa.uint64()), ("white",pa.string()), ("black",pa.string()),
    ("event",pa.string()), ("site",pa.string()), ("year",pa.uint16()),
    ("white_elo",pa.uint16()), ("black_elo",pa.uint16()), ("eco",pa.string()),
    ("result",pa.string()), ("header",pa.binary()), ("moves",pa.binary()), ("annotations",pa.binary()),
])
ALL = SCHEMA.names
META = ALL[:-3]
HEADER = ["id","header"]
HOT = ["id","moves"]
LOGICAL = ["id","header","moves","annotations"]

def packed_rows(root):
    manifest=json.loads((root/"manifest.json").read_text())
    if manifest["version"] not in (1,2):raise ValueError("physical screen requires v1/v2 uncompressed packed format")
    for seg in manifest["segments"]:
        path=root/seg["name"]
        with (path/"offsets").open("rb") as idx, (path/"headers").open("rb") as hdr, (path/"moves").open("rb") as mv, (path/"annotations").open("rb") as ann:
            offsets=[0,0,0]
            for _ in range(seg["count"]):
                id,*end=struct.unpack("<QQQQ",idx.read(32))
                blobs=[f.read(b-a) for f,a,b in zip((hdr,mv,ann),offsets,end)]
                offsets=end
                h,_start=json.loads(blobs[0])
                def name(key):
                    n=h[key]["name"]
                    return n.lower() if n is not None else None
                assert id==h["id"] and len(blobs[1])==2*h["mainline_plies"]
                yield dict(id=id,white=name("white"),black=name("black"),event=name("event"),site=name("site"),year=h["date"]["year"],
                           white_elo=h["white_elo"],black_elo=h["black_elo"],eco=h["eco"].lower() if h["eco"] is not None else None,
                           result=h["result"],header=blobs[0],moves=blobs[1],annotations=blobs[2])

def batches(root, batch_size=None):
    batch_size=BATCH if batch_size is None else batch_size
    batch=[]
    for r in packed_rows(root):
        batch.append(r)
        if len(batch)==batch_size:
            yield pa.RecordBatch.from_pylist(batch,schema=SCHEMA);batch=[]
    if batch: yield pa.RecordBatch.from_pylist(batch,schema=SCHEMA)

def canonical_digest(rows):
    h=hashlib.sha256()
    for row in rows:
        for name in ALL:
            v=row[name]
            if isinstance(v,bytes): data=b"B"+v
            elif v is None: data=b"N"
            else: data=b"J"+json.dumps(v,ensure_ascii=False).encode()
            h.update(struct.pack("<Q",len(data)));h.update(data)
    return h.hexdigest()

def write(kind,path,root):
    if kind.startswith("hybrid-"):
        # Same canonical columns, split by access temperature. Independent files
        # maintain ordinal alignment; the full digest checks the join.
        path.mkdir()
        header_codec = "zstd" if kind.endswith("-zstd") else None
        for group, columns, codec in [
            ("header",["id","header"],header_codec),
            ("moves",["id","moves"],None),
            ("annotations",["annotations"],"zstd"),
        ]:
            schema=pa.schema([SCHEMA.field(c) for c in columns])
            with pa.OSFile(str(path/(group+".arrow")),"wb") as sink:
                with pa.ipc.new_file(sink,schema,options=pa.ipc.IpcWriteOptions(compression=codec)) as f:
                    for batch in batches(root):
                        f.write_batch(batch.select(columns))
        schema=pa.schema([SCHEMA.field(c) for c in META])
        reader=pa.RecordBatchReader.from_batches(schema,(b.select(META) for b in batches(root)))
        vx.io.write(reader,str(path/"metadata.vortex"))
        return
    reader=pa.RecordBatchReader.from_batches(SCHEMA,batches(root))
    if kind.startswith("arrow"):
        codec={"arrow":None,"arrow-lz4":"lz4","arrow-zstd":"zstd"}[kind]
        with pa.OSFile(str(path),"wb") as sink:
            with pa.ipc.new_file(sink,SCHEMA,options=pa.ipc.IpcWriteOptions(compression=codec)) as f:
                for batch in reader:f.write_batch(batch)
    elif kind=="vortex":
        vx.io.write(reader,str(path))
    elif kind=="lance":
        from lance.file import LanceFileWriter
        with LanceFileWriter(str(path),schema=SCHEMA) as f:
            for batch in reader:f.write_batch(batch)
    else: raise ValueError(kind)

class Arrow:
    def __init__(self,path,columns=ALL,batch_size=None):
        self.path=path;self.mapped=pa.memory_map(str(path),"r");self.cache={};self.columns=columns;self.batch_size=BATCH if batch_size is None else batch_size
        self._reader(columns)
    def _reader(self,columns):
        k=tuple(columns)
        if k not in self.cache:
            options=pa.ipc.IpcReadOptions(included_fields=[self.columns.index(c) for c in columns])
            self.cache[k]=pa.ipc.open_file(self.mapped,options=options)
        return self.cache[k]
    def scan(self,columns):
        f=self._reader(columns)
        for i in range(f.num_record_batches):
            yield f.get_batch(i)
    def take(self,indices,columns):
        f=self._reader(columns);rows=[]
        for block, group in __import__("itertools").groupby(indices, key=lambda i:i//self.batch_size):
            local=[i%self.batch_size for i in group]
            batch=f.get_batch(block)
            rows.extend((batch.slice(local[0],1) if len(local)==1 else batch.take(pa.array(local,type=pa.int32()))).to_pylist())
        return rows
    def close(self):
        self.cache.clear();self.mapped.close()

class Vortex:
    def __init__(self,path):
        self.f=vx.open(str(path))
    def scan(self,columns):
        yield from self.f.to_arrow(columns)
    def take(self,indices,columns):
        # Vortex requires sorted indices; workload supplies sorted unique rows.
        ix=vx.array(pa.array(indices,type=pa.uint64()))
        return self.f.to_arrow(columns,indices=ix).read_all().to_pylist()
    def close(self):
        self.f=None

class Lance:
    def __init__(self,path):
        self.path=path;self.cache={}
        self._reader(ALL)
    def _reader(self,columns):
        k=tuple(columns)
        if k not in self.cache:
            from lance.file import LanceFileReader
            self.cache[k]=LanceFileReader(str(self.path),columns=columns)
        return self.cache[k]
    def scan(self,columns):
        yield from self._reader(columns).read_all(batch_size=BATCH).to_batches()
    def take(self,indices,columns):
        f=self._reader(columns)
        if hasattr(f,"take_rows"):
            return f.take_rows(indices).to_table().to_pylist()
        # Explicit fallback, not presented as native batched take.
        return [row for i in indices for row in f.read_range(i,1).to_table().to_pylist()]
    def close(self):
        self.cache.clear()

class Hybrid:
    def __init__(self,path):
        self.parts=[
            (META,Vortex(path/"metadata.vortex")),
            (["id","header"],Arrow(path/"header.arrow",["id","header"])),
            (["id","moves"],Arrow(path/"moves.arrow",["id","moves"])),
            (["annotations"],Arrow(path/"annotations.arrow",["annotations"])),
        ]
    def selected(self,columns):
        parts=self.parts
        if columns==HEADER:parts=[self.parts[1]]
        elif columns==HOT:parts=[self.parts[2]]
        elif columns==LOGICAL:parts=self.parts[1:]
        result=[];remaining=set(columns)
        for cs,r in parts:
            chosen=[c for c in cs if c in remaining]
            if chosen:result.append((r,chosen));remaining.difference_update(chosen)
        assert not remaining
        return result
    def take(self,indices,columns):
        rows=[{} for _ in indices]
        for r,cs in self.selected(columns):
            part=r.take(indices,cs)
            assert len(part)==len(rows)
            for dst,src in zip(rows,part):dst.update(src)
        return rows
    def scan(self,columns):
        selected=self.selected(columns)
        if len(selected)==1:
            r,cs=selected[0];yield from r.scan(cs);return
        # Align by row count, not backend chunk boundaries.
        its=[iter(r.scan(cs)) for r,cs in selected]
        pending=[None]*len(its)
        while True:
            for i,it in enumerate(its):
                if pending[i] is None or len(pending[i])==0:
                    pending[i]=next(it,None)
            if all(x is None for x in pending):return
            if any(x is None for x in pending):raise ValueError("hybrid column row count mismatch")
            n=min(len(x) for x in pending)
            if n==0:raise ValueError("unexpected empty hybrid batch")
            arrays={}
            for i,b in enumerate(pending):
                arrays.update(zip(b.schema.names,b.slice(0,n).columns))
                pending[i]=b.slice(n)
            yield pa.record_batch([arrays[c] for c in columns],names=columns)
    def close(self):
        for _,r in self.parts:r.close()

def open_reader(kind,path):
    return (Hybrid if kind.startswith("hybrid-") else Arrow if kind.startswith("arrow") else Vortex if kind=="vortex" else Lance)(path)

def file_bytes(path):
    return sum(p.stat().st_size for p in path.rglob("*") if p.is_file()) if path.is_dir() else path.stat().st_size

def projected_rows(reader,columns):
    for batch in reader.scan(columns):yield from batch.to_pylist()

def filter_ids(reader,selectivity,low=("åsa","東京")):
    result=[]
    columns={
        "high":["id","year"],
        "medium":["id","year","white_elo","black_elo"],
        "low":["id","year","white_elo","black_elo","white","black","site"],
        "zero":["id","year","white_elo","black_elo","event"],
    }[selectivity]
    for batch in reader.scan(columns):
        def col(name):
            array=batch.column(batch.schema.get_field_index(name))
            # Vortex projects string_view, for which Arrow compute equality kernels are not universal.
            if name in ("white","black","event","site","eco","result") and array.type!=pa.string():
                array=pc.cast(array,pa.string())
            return array
        y=col("year")
        if selectivity=="high":mask=pc.is_valid(y)
        else:
            w,b=map(col,["white_elo","black_elo"])
            mask=pc.and_kleene(pc.greater_equal(y,1980),pc.and_kleene(pc.greater_equal(w,1800),pc.greater_equal(b,1800)))
        if selectivity=="low":
            player=pc.or_kleene(pc.equal(col("white"),low[0]),pc.equal(col("black"),low[0]))
            mask=pc.and_kleene(mask,pc.and_kleene(player,pc.equal(col("site"),low[1])))
        elif selectivity=="zero":mask=pc.and_kleene(mask,pc.equal(col("event"),"missing event"))
        result.extend(pc.filter(col("id"),mask).to_pylist())
    return result

def expected_filter(row,selectivity,low=("åsa","東京")):
    y,w,b=(row[k] for k in ["year","white_elo","black_elo"])
    if selectivity=="high":return y is not None
    ok=y is not None and y>=1980 and w is not None and w>=1800 and b is not None and b>=1800
    if selectivity=="low":ok=ok and low[0] in (row["white"],row["black"]) and row["site"]==low[1]
    if selectivity=="zero":ok=ok and row["event"]=="missing event"
    return ok

def timed(fn):
    t=time.perf_counter_ns();out=fn();return time.perf_counter_ns()-t,out

def main():
    global BATCH
    p=argparse.ArgumentParser();p.add_argument("source",type=pathlib.Path);p.add_argument("out",type=pathlib.Path);p.add_argument("--kinds",nargs="+",default=["arrow","arrow-lz4","arrow-zstd","vortex","lance"]);p.add_argument("--fixture-label",default="original-generated");p.add_argument("--batch-size",type=int,default=BATCH);a=p.parse_args()
    if not 64<=a.batch_size<=65536:raise ValueError("batch size outside 64..65536")
    BATCH=a.batch_size
    a.out.mkdir(parents=True,exist_ok=False)
    n=sum(s["count"] for s in json.loads((a.source/"manifest.json").read_text())["segments"])
    assert n>0
    rng=random.Random(0x504C59);ids=[rng.randrange(n) for _ in range(128)];batch_ids=sorted(rng.sample(range(n),min(n,100)))
    chosen=set(ids+batch_ids);sample={i:r for i,r in enumerate(packed_rows(a.source)) if i in chosen}
    expected=canonical_digest(packed_rows(a.source))
    low=("åsa","東京")
    if a.fixture_label in ("cbvault-mainline-projection","native-mainline-v1/2cbh"):
        low=next(((r["white"],r["site"]) for r in packed_rows(a.source) if r["white"] and r["site"] and expected_filter(r,"medium")),low)
    filters={sel:[r["id"] for r in packed_rows(a.source) if expected_filter(r,sel,low)] for sel in ("high","medium","low","zero")}
    report={"fixture":a.fixture_label,"batch_size":BATCH,"low_predicate":low,"filter_counts":{k:len(v) for k,v in filters.items()},"games":n,"canonical_sha256":expected,"platform":platform.platform(),"versions":{k:importlib.metadata.version(k) for k in ["pyarrow","vortex-data","pylance"]},"cache":"process-warm; OS cache not dropped","scope":"Python API screen only; no native rank; selectively projected Arrow compute filtering, no predicate pushdown; header bytes duplicated for full lossless roundtrip","packed_bytes":sum(p.stat().st_size for p in a.source.rglob("*") if p.is_file()),"backends":{}}
    readers={}
    def persist():
        (a.out/"report.json").write_text(json.dumps(report,indent=2))
    for kind in a.kinds:
        rec=report["backends"][kind]={"status":"failed","samples_ns":{}}
        try:
            path=a.out/(kind+".bin")
            ns,_=timed(lambda:write(kind,path,a.source));rec["write_ns"]=ns;rec["bytes"]=file_bytes(path)
            ns,r=timed(lambda:open_reader(kind,path));rec["open_after_write_ns"]=ns
            readers[kind]=r
            actual=canonical_digest(projected_rows(r,ALL));assert actual==expected,(kind,"full digest mismatch")
            for i in ids:
                assert r.take([i],ALL)==[sample[i]],(kind,"random record mismatch",i)
            assert r.take(batch_ids,ALL)==[sample[i] for i in batch_ids],(kind,"batch mismatch")
            for sel,result in filters.items():assert filter_ids(r,sel,low)==result,(kind,"filter mismatch",sel)
            rec["status"]="ok";rec["result_digest"]=actual
        except Exception as e:
            rec["error"]=repr(e);readers.pop(kind,None)
        persist()
    # Same runner, deterministic alternating order; exact equality verified before timing.
    live=list(readers)
    for rep in range(5):
        for kind in (live if rep%2==0 else live[::-1]):
            r=readers[kind];rec=report["backends"][kind]
            def record(label,fn):
                ns,result=timed(fn);rec["samples_ns"].setdefault(label,[]).append(ns);return result
            for i in ids:
                for label,cols in [("header-random",HEADER),("move-random",HOT),("game-random",ALL),("logical-game-random",LOGICAL)]:
                    got=record(label,lambda:r.take([i],cols));assert got==[{c:sample[i][c] for c in cols}]
            assert record("batch-100",lambda:r.take(batch_ids,ALL))==[sample[i] for i in batch_ids]
            assert record("logical-batch-100",lambda:r.take(batch_ids,LOGICAL))==[{c:sample[i][c] for c in LOGICAL} for i in batch_ids]
            assert record("stream-full-digest",lambda:canonical_digest(projected_rows(r,ALL)))==expected
            for sel,result in filters.items():assert record("metadata-"+sel,lambda:filter_ids(r,sel,low))==result
            fresh=record("open-warm",lambda:open_reader(kind,a.out/(kind+".bin")));fresh.close()
            persist()
    for r in readers.values():r.close()
    ru=resource.getrusage(resource.RUSAGE_SELF);report["process_resources"]={"maxrss_kib_linux":ru.ru_maxrss,"minor_faults":ru.ru_minflt,"major_faults":ru.ru_majflt}
    persist()
    # Store report, not redundant DB payloads, in CI artifact. Failure remains visible.
    if len(readers)!=len(a.kinds):raise SystemExit("candidate failure; inspect report.json")
if __name__=="__main__":main()
