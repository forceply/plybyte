"""Paired key-width attribution, not a production acceptance gate."""
import json
import random
import statistics
import sys
from pathlib import Path

p = Path(sys.argv[1])
r = json.loads(p.read_text())
assert len(r["samples"]) == 30 and r["boundary_checked"]
rng = random.Random(74093)
def summary(a, b):
    ratios = [y / x for x, y in zip(a, b)]
    boot = sorted(statistics.median(rng.choices(ratios, k=len(ratios))) for _ in range(5000))
    return {"median_ratio": statistics.median(ratios), "ci95": [boot[125], boot[4874]],
            "median_A_ns": statistics.median(a), "median_B_ns": statistics.median(b)}
s = r["samples"]
r["comparisons"] = {}
for metric in ("scan_ns", "point_ns"):
    a = [v["A"][metric] for v in s]
    r["comparisons"][metric] = {arm: summary(a, [v[arm][metric] for v in s]) for arm in ("A2","B")}
r["comparisons"]["durable_write_ns"] = {"B": summary([v["write_A_ns"] for v in s], [v["write_B_ns"] for v in s])}
r["comparisons"]["initial_tree_ratio"] = r["initial"]["narrow"]["tree_bytes"] / r["initial"]["wide"]["tree_bytes"]
r["comparisons"]["final_tree_ratio"] = r["final"]["narrow"]["tree_bytes"] / r["final"]["wide"]["tree_bytes"]
r["qualified_for_production"] = False
p.write_text(json.dumps(r, indent=2)+"\n")
print(json.dumps(r["comparisons"], indent=2))
