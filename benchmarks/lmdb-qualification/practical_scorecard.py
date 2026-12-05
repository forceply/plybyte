#!/usr/bin/env python3
"""Summarize completed practical native reports without choosing manual plans."""
import argparse
import hashlib
import json
import pathlib
import statistics
import subprocess

def load(path):
    raw = subprocess.check_output(["zstd", "-dc", str(path)]) if path.suffix == ".zst" else path.read_bytes()
    return json.loads(raw), hashlib.sha256(raw).hexdigest()

def ratio(old, new):
    return old / new if new else None

def comparison(old, new):
    return {"baseline": old, "candidate": new,
            "speedup": ratio(old["median_ns"], new["median_ns"]),
            "tail_speedup": ratio(old["p95_nearest_rank_ns"], new["p95_nearest_rank_ns"])}

def outcome(rows):
    values = [x["speedup"] for x in rows if x["speedup"] is not None]
    return {"cases": len(values), "wins_at_least_10_percent": sum(v >= 1.1 for v in values),
            "losses_at_least_10_percent": sum(v <= 1/1.1 for v in values),
            "within_band": sum(1/1.1 < v < 1.1 for v in values),
            "median_case_speedup": statistics.median(values) if values else None}

def rss(path):
    for line in path.splitlines():
        if "Maximum resident set size (kbytes)" in line:
            return int(line.rsplit(":", 1)[1])
    return None

def report(path):
    d, sha = load(path)
    if not d["complete"] or d["skipped"]:
        raise ValueError(f"incomplete qualification: {path}")
    result = {"tier": d["tier"], "games": d["games"], "source_report_sha256": sha,
              "base_revision": d["base_revision"], "archive_sha256": d["archive_sha256"],
              "profiles": {}}
    cb = {x["id"]: {"median_ns": statistics.median(s["query_ns"] for s in x["samples"]),
                     "matches": x["matches"]} for x in d.get("cbvault", [])}
    compact = d["profiles"].get("compact", {}).get("build", {}).get("physical_bytes")
    for name, pair in d["profiles"].items():
        build = pair["build"]
        base, cand = pair["base"], pair["candidate"]
        by_id = {r["id"]:r for r in base["fragments"]}
        assert set(by_id) == {r["id"] for r in cand["fragments"]}
        fragments = []
        for row in cand["fragments"]:
            b = by_id[row["id"]]
            assert b["matches"] == row["matches"]
            ops = {k:comparison(b[k], row[k]) for k in ("full_ids", "count_free", "counted", "second") if row[k] is not None}
            diag = row["counted_diagnostics"]
            item = {"id":row["id"], "matches":row["matches"], "operations":ops,
                    "first_diagnostics":row["first_diagnostics"], "counted_diagnostics":diag}
            if row["id"] in cb:
                c = cb[row["id"]]
                assert c["matches"] == row["matches"]
                item["cbvault_full_ids"] = {**c, "candidate_speedup":ratio(c["median_ns"],row["full_ids"]["median_ns"])}
            fragments.append(item)
        patterns = []
        bp = {r["id"]:r for r in base["patterns"]}
        for row in cand["patterns"]:
            b = bp[row["id"]]
            assert b["matches"] == row["matches"]
            patterns.append({"id":row["id"],"matches":row["matches"],**comparison(b["full_ids"],row["full_ids"])})
        key = lambda x:(x["filter"],x["position"],x["occurrences"])
        bo = {key(r):r for r in base["openings"]}
        openings = []
        for row in cand["openings"]:
            b = bo[key(row)]
            assert b["occurrence_total"] == row["occurrence_total"]
            openings.append({"filter":row["filter"], "position":row["position"], "occurrences":row["occurrences"],
                             "occurrence_total":row["occurrence_total"], "explain":row["explain"], **comparison(b["ns"],row["ns"])})
        mutations = {}
        for case in sorted(set(r["case"] for r in build["mutations"])):
            values = sorted(r["ns"] for r in build["mutations"] if r["case"] == case)
            mutations[case] = {"median_ns":statistics.median(values),"observed_max_ns":values[-1],"n":len(values)}
        memory = {}
        for arm in ("base","candidate","build"):
            p = path.parent / (name+"-"+arm+".resources.txt")
            if not p.exists():
                p = p.with_suffix(p.suffix+".zst")
            if p.exists():
                raw = subprocess.check_output(["zstd","-dc",str(p)]).decode() if p.suffix==".zst" else p.read_text()
                memory[arm] = rss(raw)
        result["profiles"][name] = {
            "physical_bytes":build["physical_bytes"],
            "increment_over_compact":build["physical_bytes"]-compact if compact is not None else None,
            "table_bytes":build["table_bytes"],
            "import_ns":build["import_ns"],"cache_build_ns":build["cache_build_ns"],"compact_ns":build["compact_ns"],
            "peak_process_rss_kib":memory,"durable_mutations":mutations,
            "fragment_outcomes":{op:outcome([r["operations"][op] for r in fragments if op in r["operations"]]) for op in ("full_ids","count_free","counted","second")},
            "opening_outcomes":outcome(openings),"pattern_outcomes":outcome(patterns),
            "opening_session":comparison(base["opening_session"],cand["opening_session"]),
            "fragments":fragments,"patterns":patterns,"openings":openings}
    return result

def main():
    p = argparse.ArgumentParser()
    p.add_argument("reports",nargs="+",type=pathlib.Path)
    p.add_argument("--out",required=True,type=pathlib.Path)
    a = p.parse_args()
    d={"method":"Complete qualified same-file public API reports; actual automatic plans, no per-query profile selection. Ratios compare medians. 10% band is descriptive, not statistical significance. Small-sample p95 is observed max; process RSS includes the entire query process. CBVault CLI full-ID timing has different materialization costs and is never compared to count-free pages.","reports":[report(x) for x in a.reports]}
    a.out.write_text(json.dumps(d,indent=2)+"\n")
    for r in d["reports"]:
        for name,p in r["profiles"].items():
            print(r["tier"],name,p["fragment_outcomes"],"opening",p["opening_outcomes"])
if __name__=="__main__":
    main()
