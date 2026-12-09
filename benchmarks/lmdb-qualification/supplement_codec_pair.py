"""Hosted paired codec qualification. Full record equality is checked by each worker."""
import argparse
import hashlib
import json
import pathlib
import random
import statistics
import subprocess

p = argparse.ArgumentParser()
p.add_argument("--bins", type=pathlib.Path, required=True)
p.add_argument("--fixtures", type=pathlib.Path, required=True)
p.add_argument("--records", type=int, required=True)
p.add_argument("--kind", choices=["bare", "scalar", "rich"], required=True)
p.add_argument("--report", type=pathlib.Path, required=True)
p.add_argument("--seed", type=int, default=668291)
a = p.parse_args()
a.fixtures.mkdir(parents=True, exist_ok=False)
rng = random.Random(a.seed)
arms = {"A": ("A", "A"), "A2": ("A", "A"), "B": ("B", "B"), "B-old": ("B", "A")}

def run(exe, op, fixture):
    cmd = [str(a.bins / exe), op, str(a.fixtures / (fixture + ".pb")), a.kind, str(a.records)]
    return json.loads(subprocess.check_output(cmd, text=True))

def hashes():
    return {f.name: hashlib.file_digest(f.open("rb"), "sha256").hexdigest()
            for f in a.fixtures.glob("*.pb")}

creates = {arm: run(arm, "create", arm) for arm in ("A", "B")}
before = hashes()
assert len(before) == 2
report = dict(records=a.records, kind=a.kind, seed=a.seed, creates=creates, hashes=before, cells=[])
for mode in ("retrieve", "page", "count"):
    rows = {arm: [] for arm in arms}
    for i in range(-1, 30):
        order = list(arms)
        rng.shuffle(order)
        results = {arm: run(arms[arm][0], mode, arms[arm][1]) for arm in order}
        assert len({(r["n"], r["matches"]) for r in results.values()}) == 1
        if i >= 0:
            for arm, row in results.items():
                rows[arm].append(row)
    stats = {}
    for arm, samples in rows.items():
        ratios = [b["ns"] / x["ns"] for x, b in zip(rows["A"], samples)]
        boot = sorted(statistics.median(rng.choices(ratios, k=len(ratios))) for _ in range(4000))
        stats[arm] = dict(median_ns=statistics.median(r["ns"] for r in samples),
                          ratio=statistics.median(ratios), ci95=[boot[100], boot[3899]])
    report["cells"].append(dict(mode=mode, stats=stats, samples=rows))
    a.report.write_text(json.dumps(report, indent=2) + "\n")
    print(mode, stats, flush=True)
assert hashes() == before, "read-only comparison changed fixture bytes"
# Both the newly written and historical files are production workloads.
# Never let a fast fresh format hide a regression on an existing database.
report["regression_flags"] = [f"{c['mode']}:{arm}" for c in report["cells"]
                              for arm in ("B", "B-old") if c["stats"][arm]["ci95"][0] > 1]
report["inconclusive"] = [f"{c['mode']}:{arm}" for c in report["cells"]
                          for arm in ("B", "B-old")
                          if c["stats"][arm]["ci95"][0] <= 1 < c["stats"][arm]["ci95"][1]]
report["aa_drift"] = [c["mode"] for c in report["cells"]
                      if not c["stats"]["A2"]["ci95"][0] <= 1 <= c["stats"]["A2"]["ci95"][1]]
report["accepted"] = not report["regression_flags"]
a.report.write_text(json.dumps(report, indent=2) + "\n")
if report["regression_flags"]:
    raise SystemExit("Unresolved codec latency flags: " + ", ".join(report["regression_flags"]))
