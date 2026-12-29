"""Independent output-gated comparison. Never discard mismatched cells."""
import json
import pathlib
import re
import statistics
import sys

root = pathlib.Path(sys.argv[1])
arms = sys.argv[2:]
reports = {a: json.loads((root / f"{a}.json").read_text()) for a in arms}
ref = reports[arms[0]]["measurements"]
results = {"reference": arms[0], "arms": {}, "mismatches": []}
for a, report in reports.items():
    m = report["measurements"]
    mismatch = [k for k in ("game_count", "plies", "mainline_sha256") if m[k] != ref[k]]
    if mismatch:
        results["mismatches"].append({"arm": a, "logical": mismatch})
    cell = {k: v for k, v in report.items() if k != "measurements"}
    cell.update({k: v for k, v in m.items() if k != "queries"})
    cell["queries"] = {}
    for name, val in m.get("queries", {}).items():
        prior = ref.get("queries", {}).get(name)
        same = not mismatch and prior is not None and val["output"] == prior["output"]
        if not same:
            results["mismatches"].append({"arm": a, "query": name, "actual": val["output"], "reference": prior["output"] if prior else None})
        row = {k: v for k, v in val.items() if k != "samples_ns"}
        samples = val["samples_ns"]
        assert samples and all(isinstance(t,int) and t>=0 for t in samples)
        row.update(parity=same, median_ns=statistics.median(samples),
                   p95_ns=sorted(samples)[(len(samples)*95+99)//100-1], observations=len(samples))
        if same:
            row["speedup_vs_reference"] = statistics.median(prior["samples_ns"]) / max(row["median_ns"], 1)
        cell["queries"][name] = row
    for name in ("canonical_file_export", "stream_file_copy"):
        if name in report:
            e=report[name]
            if e["mainline_sha256"]!=ref["mainline_sha256"] or e["game_count"]!=ref["game_count"]:
                results["mismatches"].append({"arm":a,"export":name})
    time = (root / f"{a}.time.txt").read_text()
    cell["peak_process_rss_kib"] = int(re.search(r"Maximum resident set size \(kbytes\):\s+(\d+)", time).group(1))
    cell["logical_parity"] = not mismatch
    results["arms"][a] = cell
# Typed canonical projection is a separately qualified export scope.
projected = {a: r["canonical_projected_game_export"] for a, r in reports.items()
             if "canonical_projected_game_export" in r}
if projected:
    complete = {a: e for a, e in projected.items() if e.get("status") == "complete"}
    all_complete = len(complete) == len(reports)
    exact = all_complete and len({e["pgn_sha256"] for e in complete.values()}) == 1
    for a,e in complete.items():
        if e["mainline_sha256"] != ref["mainline_sha256"] or e["game_count"] != ref["game_count"]:
            results["mismatches"].append({"arm": a, "export": "canonical_projected_game_export"})
    results["projected_export"] = {"complete_all": all_complete, "exact_byte_parity": exact, "arms": projected}
(root / "summary.json").write_text(json.dumps(results, indent=2) + "\n")
print("reports",len(reports),"mismatches",len(results["mismatches"]))
# Whole run must explicitly fail for a logical or shared query mismatch.
assert not results["mismatches"]
