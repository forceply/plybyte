#!/usr/bin/env python3
"""P2 reader protocol adapter: typed retrieval, no new physical format.
Uses P2's existing Arrow/Vortex/Lance writers/readers from screen.py.
"""
import hashlib,json,os,pathlib,resource,struct,sys,time
os.environ.setdefault("OMP_NUM_THREADS","1")
ROOT=pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/"benchmarks/p2"))
import screen
import pyarrow as pa
pa.set_cpu_count(1)
pa.set_io_thread_count(1)
def digest(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def decode(r,body):
    header,start=json.loads(r["header"])
    if r["id"]!=header["id"]:raise ValueError("header id mismatch")
    if not body:return header
    raw=r["moves"]
    if len(raw)!=2*header["mainline_plies"]:raise ValueError("move count mismatch")
    if r["annotations"]:
        side=json.loads(r["annotations"]);initial=side["initial"];nodes=side["nodes"]
        if len(nodes)!=len(raw)//2:raise ValueError("annotation count mismatch")
    else:
        initial=[];nodes=None
    moves=[]
    for i,(word,) in enumerate(struct.iter_unpack("<H",raw)):
        annotation,alternatives=nodes[i] if nodes is not None else ({"before":[],"after":[],"nags":[]},[])
        moves.append({"word":word,"annotation":annotation,"alternatives":alternatives})
    return {"header":header,"start":start,"line":{"initial_comments":initial,"moves":moves}}
def main():
    kind,corpus,plan,case,metric,corpus_sha,plan_sha,scratch,threads=sys.argv[1:]
    corpus=pathlib.Path(corpus);plan=pathlib.Path(plan);scratch=pathlib.Path(scratch)
    if threads!="1" or metric!="retrieval" or case not in ("header-random","game-random"):
        print(json.dumps({"status":"unsupported","reason":"single-thread retrieval only"}));return
    if digest(corpus)!=corpus_sha or digest(plan)!=plan_sha:raise ValueError("input digest mismatch")
    p=json.loads(plan.read_text())
    if p["canonical_sha256"]!=corpus_sha:raise ValueError("plan corpus mismatch")
    c=next(c for c in p["cases"] if c["id"]==case);ids=c["ids"]
    if ids!=sorted(set(ids)):raise ValueError("reader requires sorted unique IDs")
    source=pathlib.Path(os.environ["PLYBYTE_PACKED_CONTROL"])
    # Control produced directly from the canonical JSONL by the pinned Rust store.
    identity=json.loads((source.parent/"column-source-identity.json").read_text())
    if identity["canonical_sha256"]!=corpus_sha or identity["record_count"]!=p["record_count"]:raise ValueError("control mismatch")
    path=scratch/"data"
    start=time.perf_counter_ns()
    if not scratch.exists():
        scratch.mkdir();screen.write(kind,path,source)
        (scratch/"identity.json").write_text(json.dumps({"kind":kind,"corpus":corpus_sha}))
    if json.loads((scratch/"identity.json").read_text())!={"kind":kind,"corpus":corpus_sha}:raise ValueError("scratch identity mismatch")
    reader=screen.open_reader(kind,path);prepare=time.perf_counter_ns()-start
    body=case=="game-random"
    columns=screen.LOGICAL if body else screen.HEADER
    def operation():
        rows=reader.take([i-1 for i in ids],columns)
        if [r["id"] for r in rows]!=ids:raise ValueError("retrieval id order mismatch")
        return [decode(r,body) for r in rows]
    warm=operation();samples=[]
    for _ in range(30):
        start=time.perf_counter_ns();actual=operation();samples.append(time.perf_counter_ns()-start)
        if actual!=warm:raise ValueError("timed result changed")
    reader.close()
    print(json.dumps({"identity":{"corpus_sha256":corpus_sha,"plan_sha256":plan_sha,"case_id":case,"metric":metric},
        "samples_ns":samples,"result":warm,"timed_result":warm,"resources":{"prepare_open_ns":prepare,"scratch_bytes":screen.file_bytes(path),"process_peak_rss_kib":resource.getrusage(resource.RUSAGE_SELF).ru_maxrss,"binding":"Python","storage":kind}}))
if __name__=="__main__":main()
