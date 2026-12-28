#!/usr/bin/env python3
"""Compare native, identical logical PGN work against an immutable old binary.

Linux runner: isolated child max RSS from GNU time where available; wait4
fallback includes the fork-parent RSS floor. Raw paired rotated measurements,
SHA-256 of input and binaries, full logical digest and exact roundtrip.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import statistics
import shutil
import subprocess
import tempfile

def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

def run(binary, corpus, count, variant, mode, iteration):
    with tempfile.TemporaryFile() as stdout, tempfile.TemporaryFile() as stderr:
        args=[str(binary), str(corpus), str(count), mode]
        time_bin=shutil.which("time")
        if time_bin and Path(time_bin).is_file():
            with tempfile.TemporaryDirectory() as tmp:
                rss_file=Path(tmp)/"rss"
                proc=subprocess.run([time_bin,"-f","%M","-o",str(rss_file),*args],
                                    stdout=stdout,stderr=stderr)
                rss=int(rss_file.read_text().strip().splitlines()[-1]) if proc.returncode == 0 else 0
            rss_method="gnu-time"
        else:
            proc = subprocess.Popen(args, stdout=stdout, stderr=stderr)
            pid, status, usage = os.wait4(proc.pid, 0)
            proc.returncode = os.waitstatus_to_exitcode(status)
            assert pid == proc.pid
            rss=usage.ru_maxrss
            rss_method="wait4-includes-fork-parent-floor"
        stdout.seek(0)
        stderr.seek(0)
        if proc.returncode:
            raise RuntimeError(f"{variant}/{mode}: {stderr.read().decode(errors='replace')}")
        result = json.load(stdout)
    assert result["games"] == count and result["mode"] == mode
    result.update(variant=variant, round=iteration, peak_rss_kib=rss,rss_method=rss_method)
    return result

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--baseline", type=Path, required=True)
    p.add_argument("--candidate", type=Path, required=True)
    p.add_argument("--corpus", type=Path, required=True)
    p.add_argument("--corpus-sha256", required=True)
    p.add_argument("--count", type=int, required=True)
    p.add_argument("--rounds", type=int, default=5)
    p.add_argument("--output", type=Path, required=True)
    a = p.parse_args()
    assert a.rounds >= 3 and a.count > 0
    assert sha(a.corpus) == a.corpus_sha256
    paths = {"baseline": a.baseline.resolve(), "candidate": a.candidate.resolve()}
    def invoke(v, m, i):
        r = run(paths[v], a.corpus, a.count, v, m, i)
        print(json.dumps(r, sort_keys=True), flush=True)
        return r
    report = {"corpus_sha256":a.corpus_sha256,"games":a.count,
              "binary_sha256":{v:sha(b) for v,b in paths.items()},
              "rounds":a.rounds,"rows":[],"medians":{}}
    rows=report["rows"]
    rows.extend(invoke(v,"parity",0) for v in paths)
    a0,b0=rows
    for k in ("games","mainline_plies","all_plies","semantic_sha256"):
        assert a0[k] == b0[k], (k,a0,b0)
    assert len(a0["semantic_sha256"]) == 64
    for mode in ("read","write"):
        for v in paths:
            invoke(v,mode,-1)  # warmup excluded
        for i in range(a.rounds):
            for v in (list(paths) if i%2==0 else list(reversed(paths))):
                r=invoke(v,mode,i)
                assert all(r[k]==a0[k] for k in ("games","mainline_plies","all_plies"))
                rows.append(r)
        key="wall_ns" if mode=="read" else "write_ns"
        med={v:statistics.median(r[key] for r in rows if r["variant"]==v and r["mode"]==mode)
             for v in paths}
        report["medians"][mode]={**med,"speedup":med["baseline"]/med["candidate"]}
        print(mode, report["medians"][mode],flush=True)
        a.output.parent.mkdir(parents=True,exist_ok=True)
        a.output.write_text(json.dumps(report,indent=2)+"\n")
if __name__ == "__main__":
    main()
