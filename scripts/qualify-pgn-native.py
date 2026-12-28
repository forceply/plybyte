#!/usr/bin/env python3
"""Same-work native import, reopen and PGN export, with full record parity."""
import argparse
import hashlib
import json
from pathlib import Path
import statistics
import subprocess
import tempfile
import time

def sha(p):
    with p.open("rb") as f:
        return hashlib.file_digest(f,"sha256").hexdigest()

def command(args):
    t=time.perf_counter_ns()
    c=subprocess.run(list(map(str,args)),check=True,capture_output=True,text=True)
    return time.perf_counter_ns()-t,c.stdout

def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ("baseline","candidate","parity","corpus","output"):
        p.add_argument("--"+name,type=Path,required=True)
    p.add_argument("--count",type=int,required=True)
    p.add_argument("--rounds",type=int,default=3)
    a=p.parse_args()
    assert a.count>0 and a.rounds>=3
    paths={"baseline":a.baseline.resolve(),"candidate":a.candidate.resolve()}
    corpus=a.corpus.resolve()
    _,source=command([a.parity,corpus,a.count,"parity"])
    source=json.loads(source)
    report={"corpus_sha256":sha(corpus),"count":a.count,"source":source,
            "binary_sha256":{k:sha(v) for k,v in paths.items()},"rows":[],"medians":{}}
    common_json=None
    for profile in ("compact","balanced","extended"):
        rows=[]
        for i in range(a.rounds):
            for v in (list(paths) if i%2==0 else list(reversed(paths))):
                exe=paths[v]
                with tempfile.TemporaryDirectory() as tmp:
                    d=Path(tmp); db=d/"work.pbyte"; pg=d/"out.pgn"; js=d/"out.jsonl"
                    command([exe,"create",db,profile])
                    imp,raw=command([exe,"import",db,corpus])
                    assert json.loads(raw)["committed"]==a.count,raw
                    _,raw=command([exe,"stats",db])
                    stats=json.loads(raw)
                    assert stats["records"]==a.count,stats
                    _,raw=command([exe,"verify",db])
                    assert json.loads(raw)["verified"] == a.count,raw
                    exp,_=command([exe,"export",db,pg])
                    command([exe,"export",db,js])
                    _,raw=command([a.parity,pg,a.count,"parity"])
                    parsed=json.loads(raw)
                    assert parsed["semantic_sha256"]==source["semantic_sha256"], (profile,v,parsed,source)
                    logical=sha(js)
                    if common_json is None: common_json=logical
                    assert common_json==logical,(profile,v,common_json,logical)
                    row={"profile":profile,"variant":v,"round":i,"import_ns":imp,"export_ns":exp,
                         "logical_jsonl_sha256":logical,"pgn_sha256":sha(pg),"pgn_bytes":pg.stat().st_size,
                         "pgn_semantic_sha256":parsed["semantic_sha256"],"stats":stats}
                    print(json.dumps(row),flush=True); rows.append(row)
        report["rows"].extend(rows)
        report["medians"][profile]={}
        for key in ("import_ns","export_ns"):
            median={v:statistics.median(r[key] for r in rows if r["variant"]==v) for v in paths}
            report["medians"][profile][key]={**median,"speedup":median["baseline"]/median["candidate"]}
        a.output.parent.mkdir(parents=True,exist_ok=True)
        a.output.write_text(json.dumps(report,indent=2)+"\n")
if __name__=="__main__":
    main()
