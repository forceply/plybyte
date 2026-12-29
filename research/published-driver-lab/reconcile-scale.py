"""Aggregate actual separate-runner 10M artifacts, including partial/failure.

No speed ratios across runner instances. Refuse all parity and timings for
incomplete/mismatched records; retain actual failure phases and resources.
"""
import hashlib
import json
import pathlib
import re
import statistics
import sys

root=pathlib.Path(sys.argv[1])
arms=("pgn-stream","pgn-disk","pgn-resident","scidvault","compact","balanced","extended")
report={"requested_games":10_000_000,"mode":"separate hosted runner scale pilot; no paired speedup claim","arms":{},"mismatches":[]}
sources={}
complete={}
for arm in arms:
    p=root/f"actual-10m-{arm}"
    row={"status":"not-delivered"}
    report["arms"][arm]=row
    if not p.is_dir():continue
    hashes=p/"RESULTS-SHA256SUMS"
    if hashes.is_file():
        for l in hashes.read_text().splitlines():
            h,name=l.split(maxsplit=1)
            rel=pathlib.Path(name.removeprefix("evidence/"))
            data=(p/rel).read_bytes()
            assert hashlib.sha256(data).hexdigest()==h,(arm,name)
    else:
        row["status"]="missing-receipt-hashes"
        continue
    row["status"]="incomplete"
    source=p/"corpus.json"
    if source.is_file():
        s=json.loads(source.read_text())
        assert s["selected_first_games"]==10_000_000
        sources[arm]=s["selected_sha256"]
        row["source"]=s
    for kind in ("phases.txt","environment.txt"):
        f=p/kind
        if f.is_file():row[kind]=f.read_text()
    resources=p/"resources.txt"
    if resources.is_file():
        t=resources.read_text()
        m=re.search(r"Maximum resident set size \(kbytes\):\s+(\d+)",t)
        if m:row["peak_process_rss_kib"]=int(m.group(1))
        x=re.search(r"Exit status:\s+(\d+)",t)
        if x:row["exit_status"]=int(x.group(1))
    f=p/"report.json"
    if not f.is_file() or not f.stat().st_size:continue
    r=json.loads(f.read_text());m=r["measurements"]
    if m["game_count"]!=10_000_000 or arm not in sources:
        row["status"]="incomplete-record-count"
        continue
    if row.get("exit_status")!=0:
        row["status"]="failed-execution"
        continue
    complete[arm]=r;row["status"]="complete-awaiting-parity"
    row["measurements"]={k:v for k,v in r.items() if k!="measurements"}
    row["measurements"].update({k:v for k,v in m.items() if k!="queries"})
    row["queries"]={}
    for name,q in m.get("queries",{}).items():
        ns=q["samples_ns"]
        assert len(ns)==3 and all(isinstance(x,int) and x>=0 for x in ns)
        row["queries"][name]={"output":q["output"],"median_ns":statistics.median(ns),"observations":len(ns),"first_ns":q.get("first_after_catalogue_ns",q.get("first_after_preparation_ns")),"preparation_ns":q.get("preparation_ns"),"retained_bytes":q.get("retained_bytes")}
if len(set(sources.values()))>1:
    report["mismatches"].append({"source_prefix_hashes":sources})
ref=next((a for a in ("pgn-disk","balanced","compact","extended","scidvault","pgn-resident","pgn-stream") if a in complete),None)
report["reference"]=ref
if ref:
    want=complete[ref]["measurements"]
    for arm,r in complete.items():
        m=r["measurements"];row=report["arms"][arm]
        parity=not len(set(sources.values()))>1 and all(m[k]==want[k] for k in ("game_count","plies","mainline_sha256"))
        for name,q in m.get("queries",{}).items():
            other=want.get("queries",{}).get(name)
            ok=parity and other is not None and q["output"]==other["output"]
            row["queries"][name]["parity"]=ok
            if not ok:report["mismatches"].append({"arm":arm,"query":name})
        for name in ("canonical_file_export","stream_file_copy"):
            if name in r:
                e=r[name]
                if e["game_count"]!=10_000_000 or e["mainline_sha256"]!=want["mainline_sha256"]:
                    parity=False;report["mismatches"].append({"arm":arm,"export":name})
        row["logical_parity"]=parity
        if not parity:report["mismatches"].append({"arm":arm,"logical_or_corpus":True})
        row["status"]="complete-parity" if parity and all(q["parity"] for q in row["queries"].values()) else "complete-with-mismatch"
report["complete_arms"]=len(complete)
report["qualified_all"]=len(complete)==len(arms) and not report["mismatches"]
(root/"scale-summary.json").write_text(json.dumps(report,indent=2)+"\n")
print(json.dumps({"complete_arms":report["complete_arms"],"qualified_all":report["qualified_all"],"mismatches":report["mismatches"]}))
