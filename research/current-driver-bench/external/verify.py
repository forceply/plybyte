#!/usr/bin/env python3
"""Verify the complete declared external comparison, preserving partial evidence."""
import argparse
import json
import pathlib
import statistics

p = argparse.ArgumentParser(description=__doc__)
p.add_argument("evidence", type=pathlib.Path)
p.add_argument("--engine", required=True, choices=("scid", "brett", "aix", "ruru"))
a = p.parse_args()
oracle = json.loads((a.evidence / "oracle.json").read_text())
assert set(oracle) == {"all", "event", "root", "e4"}, oracle
for key, (count, ids) in oracle.items():
    assert type(count) is int and count >= 0, (key, count)
    assert len(ids) == min(25, count), (key, ids)
    assert ids == sorted(set(ids)) and all(type(i) is int and 1 <= i <= oracle["all"][0] for i in ids), (key, ids)

expected = {f"{profile}.result.json": profile for profile in ("compact", "balanced", "extended")}
if a.engine in ("scid", "brett"):
    expected.update({"official-scid.result.json": "official-scid", "scidvault.result.json": "scidvault"})
if a.engine == "brett":
    expected["brett.result.json"] = "brett"
elif a.engine == "aix":
    expected["aix.result.json"] = "en-croissant-aix"
elif a.engine == "ruru":
    expected["ruru.result.json"] = "ruruchess"
summary = {}
micro = {}
errors = []
for filename in sorted(set(expected) | {f.name for f in a.evidence.glob("*.result.json")}):
    try:
        assert filename in expected, "unexpected result file"
        f = a.evidence / filename
        assert f.is_file() and f.stat().st_size, "missing or empty result"
        r = json.loads(f.read_text())
        assert r["engine"] == expected[filename], (r["engine"], expected[filename])
        assert r["engine"] not in summary, "duplicate engine"
        assert set(r["results"]) == set(oracle), (set(r["results"]), set(oracle))
        for k, v in r["results"].items():
            assert v["output"] == oracle[k], (k, v["output"], oracle[k])
            assert len(v["samples_ns"]) == 15 and all(type(n) is int and n > 0 for n in v["samples_ns"]), k
        measured = {}
        if "micro" in r:
            for k, v in r["micro"].items():
                want = oracle["all"] if k.endswith("page") else oracle["all"][0]
                assert v["output"] == want, (k, v["output"], want)
                assert v["batch"] == 1024 and len(v["batch_samples_ns"]) == 30
                assert all(type(n) is int and n > 0 for n in v["batch_samples_ns"])
                measured[k] = statistics.median(v["batch_samples_ns"]) / v["batch"]
        summary[r["engine"]] = {k: statistics.median(v["samples_ns"]) / 1e6 for k, v in r["results"].items()}
        if "micro" in r:
            micro[r["engine"]] = measured
    except (AssertionError, OSError, ValueError, KeyError, TypeError) as e:
        errors.append(f"{filename}: {e}")
(a.evidence / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
(a.evidence / "micro-summary-ns.json").write_text(json.dumps(micro, indent=2) + "\n")
qualified = not errors and set(summary) == set(expected.values())
(a.evidence / "qualification.json").write_text(json.dumps({
    "qualified": qualified, "expected_engines": sorted(expected.values()),
    "completed_engines": sorted(summary), "errors": errors,
    "output_contract": "exact game count and first 25 ordered fixture ordinals",
    "limitations": "does not prove full membership or annotated record equivalence",
}, indent=2) + "\n")
print(json.dumps(summary, indent=2))
assert qualified, errors
