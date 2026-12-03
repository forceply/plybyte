#!/usr/bin/env python3
"""Release-mode paired benchmark runner with retained failure evidence."""
import argparse
import hashlib
import json
import math
import os
import pathlib
import platform
import re
import statistics
import subprocess

def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False).encode()).hexdigest()

def percentile(s, p):
    return sorted(s)[(p * len(s) + 99) // 100 - 1]

def cpu_name():
    if pathlib.Path("/proc/cpuinfo").exists():
        for line in pathlib.Path("/proc/cpuinfo").read_text().splitlines():
            if line.startswith("model name"):
                return line.split(":", 1)[1].strip()
    return platform.processor() or platform.machine()

def measure(exe, args, timeout, identity=None, expected_timed=None):
    try:
        proc = subprocess.run([exe, *args], text=True, capture_output=True, timeout=timeout)
        if proc.returncode:
            return {"status": "failed", "samples_ns": [], "result_digest": None,
                    "notes": f"exit {proc.returncode}: {proc.stderr[-2000:]}"}
        r = json.loads(proc.stdout)
        if r.get("status") == "unsupported":
            return {"status": "unsupported", "samples_ns": [], "result_digest": None,
                    "notes": str(r.get("reason", "unspecified"))}
        if r.get("status", "ok") != "ok":
            raise ValueError("candidate reported failure")
        if identity is not None and r.get("identity") != identity:
            raise ValueError("candidate corpus, plan, case or metric identity differs")
        samples = r["samples_ns"]
        if len(samples) < 30 or any(type(x) is not int or x < 0 for x in samples):
            raise ValueError("at least 30 nonnegative integer nanosecond samples required")
        if "result_sha256" in r:
            # Digest-only verification is allowed solely in strict oracle-gated mode.
            full_digest=r["result_sha256"]
            if identity is None or expected_timed is None or not isinstance(full_digest,str) or not re.fullmatch("[0-9a-f]{64}",full_digest):
                raise ValueError("invalid/unqualified streaming digest")
            if "result" in r and digest(r["result"]) != full_digest:
                raise ValueError("streamed digest differs from materialized result")
        else:
            full_digest=digest(r["result"])
        record = {"status": "ok", "samples_ns": samples, "result_digest": full_digest,
                  "median_ns": statistics.median(samples), "p95_ns": percentile(samples, 95),
                  "p99_ns": percentile(samples, 99) if len(samples) >= 100 else None,
                  "resources": r.get("resources", {})}
        if expected_timed is not None:
            record["timed_result_digest"]=digest(r["timed_result"])
        if "items_per_second" in r:
            throughput = r["items_per_second"]
            if type(throughput) not in (int, float) or not math.isfinite(throughput) or throughput <= 0:
                raise ValueError("invalid throughput")
            record["items_per_second"] = throughput
        return record
    except (OSError, ValueError, KeyError, TypeError, AttributeError, subprocess.TimeoutExpired) as e:
        return {"status": "failed", "samples_ns": [], "result_digest": None, "notes": str(e)}

def main():
    p = argparse.ArgumentParser()
    p.add_argument("--baseline", required=True)
    p.add_argument("--candidate", required=True)
    p.add_argument("--baseline-arg", action="append", default=[])
    p.add_argument("--candidate-arg", action="append", default=[])
    p.add_argument("--baseline-revision")
    p.add_argument("--candidate-revision")
    p.add_argument("--corpus-sha256", required=True)
    p.add_argument("--workload", required=True)
    p.add_argument("--output", required=True)
    p.add_argument("--runs", type=int, default=5)
    p.add_argument("--threads", type=int, default=1)
    p.add_argument("--cache-state", choices=["warm", "process-cold", "os-cold-verified"], default="warm")
    p.add_argument("--timeout", type=int, default=300)
    p.add_argument("--expected-digest")
    p.add_argument("--expected-timed-digest")
    p.add_argument("--plan-sha256")
    p.add_argument("--case-id")
    p.add_argument("--metric")
    p.add_argument("--baseline-implementation", default="baseline")
    p.add_argument("--candidate-implementation", default="candidate")
    a = p.parse_args()
    if a.runs < 5 or a.threads < 1 or not re.fullmatch("[0-9a-f]{64}", a.corpus_sha256):
        p.error("need five pairs, positive threads and a SHA-256 corpus identity")
    for value in (a.expected_digest,a.expected_timed_digest,a.plan_sha256):
        if value is not None and not re.fullmatch("[0-9a-f]{64}",value):
            p.error("invalid expected digest or plan identity")
    if any((a.plan_sha256,a.case_id,a.metric)) and not all((a.plan_sha256,a.case_id,a.metric,a.expected_digest)):
        p.error("strict mode requires plan, case, metric and oracle digest")
    identity = ({"corpus_sha256":a.corpus_sha256,"plan_sha256":a.plan_sha256,"case_id":a.case_id,"metric":a.metric} if a.plan_sha256 else None)
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    env = {"os": platform.platform(), "arch": platform.machine(), "cpu": cpu_name(),
           "threads": a.threads, "cache_state": a.cache_state, "logical_cpus": os.cpu_count()}
    records = []
    configs = [("baseline", a.baseline, a.baseline_arg, a.baseline_revision or revision),
               ("candidate", a.candidate, a.candidate_arg, a.candidate_revision or revision)]
    for i in range(a.runs):
        for name, exe, args, rev in (configs if i % 2 == 0 else reversed(configs)):
            exe_path = pathlib.Path(exe)
            exe_hash = hashlib.sha256(exe_path.read_bytes()).hexdigest() if exe_path.is_file() else None
            records.append({"schema_version": 1, "contract_version": 1, "revision": rev,
                            "harness_revision": revision, "backend": name, "workload": a.workload,
                            "corpus_sha256": a.corpus_sha256, "profile": "release", "environment": env,
                            "pair": i, "executable_sha256": exe_hash, "command": [exe, *args],
                            "implementation": a.baseline_implementation if name=="baseline" else a.candidate_implementation,
                            "plan_sha256":a.plan_sha256,"case_id":a.case_id,"metric":a.metric,
                            **measure(exe, args, a.timeout, identity, a.expected_timed_digest)})
    digests = {r["result_digest"] for r in records if r["status"] == "ok"}
    mismatch = len(digests) > 1 or (a.expected_digest is not None and any(d != a.expected_digest for d in digests))
    if a.expected_timed_digest is not None:
        mismatch = mismatch or any(r.get("timed_result_digest") != a.expected_timed_digest for r in records if r["status"]=="ok")
    if mismatch:
        for r in records:
            if r["status"] == "ok":
                r["status"] = "failed"
                r["notes"] = "semantic mismatch against pair or independent oracle; comparison rejected"
    comparable = all(r["status"] == "ok" for r in records)
    summary = {"comparable": comparable, "semantic_mismatch": mismatch, "pairs": a.runs,
               "status_counts": {s: sum(r["status"] == s for r in records) for s in ("ok", "failed", "unsupported")},
               "ratios": {}}
    if comparable:
        for metric in ("median_ns", "p95_ns", "p99_ns", "items_per_second"):
            values = []
            for i in range(a.runs):
                base = next(r for r in records if r["pair"] == i and r["backend"] == "baseline").get(metric)
                head = next(r for r in records if r["pair"] == i and r["backend"] == "candidate").get(metric)
                if base and head:
                    values.append(head / base if metric == "items_per_second" else base / head)
            if values:
                summary["ratios"][metric] = {"baseline_vs_candidate_speedup": values,
                    "median": statistics.median(values), "min": min(values), "max": max(values),
                    "stdev": statistics.stdev(values) if len(values) > 1 else None}
    output = pathlib.Path(a.output)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(records, indent=2, allow_nan=False) + "\n")
    output.with_suffix(".summary.json").write_text(json.dumps(summary, indent=2, allow_nan=False) + "\n")
    if mismatch or summary["status_counts"]["failed"]:
        raise SystemExit("comparison failed; evidence retained")

if __name__ == "__main__":
    main()
