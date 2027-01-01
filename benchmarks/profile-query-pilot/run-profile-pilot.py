#!/usr/bin/env python3
"""Local, source-preserving profile qualification using released CLI and independent PlyBridge proof.
Run only with exclusive CPU slot. Each profile DB is fresh; after receipts are saved, delete only this
owned disposable DB tree. This is a diagnostic screen (not paired speed ranking).
"""
import argparse, hashlib, json, os, pathlib, shutil, signal, subprocess, tempfile, time, traceback

HERE = pathlib.Path(__file__).resolve().parent
PBRIDGE_SHA = "fc46c3f9d64df7194482c7c59b625e8751ec284a5018e413cc69b973c03b438d"
PBYTE_SHA = "48fb09077b2bfa5f6fb71b0169b5e15b78ba03e1f43876a710b8c7c97b5cfdfb"
FLOOR = 2 * (1 << 30)
BUDGET = 1 << 30
LOG_LIMIT = 16 * (1 << 20)
CASES = json.loads((HERE / "expected.json").read_text())["corpora"]
PROFILES = {"compact": ("compact", False), "balanced": ("balanced", False),
            "extended": ("extended", False), "balanced-material": ("balanced", True)}
def sha(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for data in iter(lambda: f.read(1 << 20), b""): h.update(data)
    return h.hexdigest()
def tree_bytes(root):
    return sum(p.stat().st_size for p in root.rglob("*") if p.is_file())
def guard(scratch, outdir, stdout, stderr, *, log_limit=LOG_LIMIT, disk_usage=shutil.disk_usage,
          measure_tree=tree_bytes):
    # Check both paths even when they happen to share one volume; a distinct
    # evidence destination must not escape the free-space reserve.
    if disk_usage(scratch).free < FLOOR: return "scratch free space below 2 GiB guard"
    if disk_usage(outdir).free < FLOOR: return "output free space below 2 GiB guard"
    if measure_tree(scratch) > BUDGET: return "owned DB exceeds 1 GiB pilot cap"
    if stdout.stat().st_size + stderr.stat().st_size > log_limit: return "log limit"
    return None
def save(path, data):
    with path.open("x") as f: json.dump(data, f, indent=2); f.write("\n")
def run(outdir, name, args, scratch, *, max_seconds=600, log_limit=LOG_LIMIT):
    stdout = outdir / (name+".json")
    stderr = outdir / (name+".stderr")
    start = time.monotonic()
    fault = None
    with stdout.open("xb") as out, stderr.open("xb") as err:
        p = subprocess.Popen([str(x) for x in args], stdout=out, stderr=err, cwd=scratch, start_new_session=True)
        try:
            while True:
                pid, status, usage = os.wait4(p.pid, os.WNOHANG)
                if pid:
                    p.returncode = os.waitstatus_to_exitcode(status)
                    # The child can exceed a budget and exit between polls.
                    # A successful exit alone is never evidence admission.
                    fault = guard(scratch, outdir, stdout, stderr, log_limit=log_limit)
                    if time.monotonic() - start > max_seconds: fault = "deadline"
                    break
                fault = guard(scratch, outdir, stdout, stderr, log_limit=log_limit)
                if time.monotonic() - start > max_seconds: fault = "deadline"
                if fault:
                    os.killpg(p.pid, signal.SIGTERM)
                    try:
                        p.wait(timeout=3)
                    except subprocess.TimeoutExpired:
                        os.killpg(p.pid, signal.SIGKILL)
                        p.wait()
                    break
                time.sleep(0.025)
        finally:
            if p.returncode is None:
                os.killpg(p.pid, signal.SIGKILL); p.wait()
    result = {"seconds": time.monotonic()-start, "exit": p.returncode, "guard": fault,
              "peak_rss_kib": None if fault else usage.ru_maxrss}
    save(outdir/(name+".perf.json"), result)
    if fault or p.returncode != 0: raise RuntimeError(f"{name}: {result}")
    return json.loads(stdout.read_text()), result
def main():
    ap=argparse.ArgumentParser()
    ap.add_argument("corpus",choices=CASES)
    ap.add_argument("--cli", type=pathlib.Path, required=True)
    ap.add_argument("--source", type=pathlib.Path, required=True)
    ap.add_argument("--plybridge", type=pathlib.Path, required=True)
    ap.add_argument("--rebuilt-bridge-sha256",
                    help="allow a separately rebuilt exact-source tool; explicit new binary hash, not the measured executable")
    ap.add_argument("--out", type=pathlib.Path, required=True, help="must not exist")
    ap.add_argument("--scratch-parent", type=pathlib.Path, required=True)
    ap.add_argument("--profile",choices=PROFILES,action="append")
    ap.add_argument("--runs",type=int,default=3)
    a=ap.parse_args()
    if not __debug__: ap.error("Python optimized mode disables evidence assertions")
    if not 1 <= a.runs <= 5: ap.error("runs must be 1..5")
    cli=a.cli.resolve(); bridge=a.plybridge.resolve()
    bridge_sha=sha(bridge)
    if sha(cli)!=PBYTE_SHA:
        ap.error("exact measured official PlyByte CLI executable hash required")
    if bridge_sha!=PBRIDGE_SHA and bridge_sha!=a.rebuilt_bridge_sha256:
        ap.error("PlyBridge binary differs; supply independently built exact-source tool and its explicit SHA")
    if a.rebuilt_bridge_sha256 and bridge_sha!=a.rebuilt_bridge_sha256:
        ap.error("explicit rebuilt executable checksum mismatch")
    source=a.source.resolve()
    baseline=CASES[a.corpus]
    if source.stat().st_size!=baseline["source_bytes"] or sha(source)!=baseline["source_sha256"]:
        ap.error("source does not match the exact immutable corpus")
    oracle=baseline
    config=baseline["query_config"]
    expected=baseline["records"]
    reference_digest=baseline["logical_sha256"]
    scratch_parent=a.scratch_parent.resolve()
    output=a.out.resolve()
    if not scratch_parent.is_dir(): ap.error("scratch parent must exist")
    if shutil.disk_usage(output.parent).free < FLOOR: ap.error("output parent below free-space guard")
    output.mkdir(mode=0o700)
    report={"scope":"Independent fresh profile screen; same released CLI import/base and source, same cached PlyBridge exact query contract. Warm repeated native trials; independent per-profile execution, no paired speed ranking. Peak RSS from individual child wait4, elapsed includes process startup; raw internal trials retained.",
            "source_sha256":baseline["source_sha256"],"baseline_receipt_sha256":baseline["source_receipt_sha256"],
            "logical_sha256":reference_digest,"records":expected,"plybyte_cli_sha256":PBYTE_SHA,
            "plybridge_cli_sha256":bridge_sha,
            "plybridge_matches_measured_executable":bridge_sha==PBRIDGE_SHA,
            "rebuild_source_assertion":"Caller attests exact source revision; binary identity does not prove source." if bridge_sha!=PBRIDGE_SHA else None,
            "profiles":{}}
    for name in a.profile or PROFILES:
        if shutil.disk_usage(scratch_parent).free < FLOOR+BUDGET:
            report["stopped"]="Insufficient 3 GiB startup headroom"; break
        profile,material=PROFILES[name]
        out=output/name; out.mkdir()
        arm={"status":"invalid"}
        report["profiles"][name]=arm
        try:
            with tempfile.TemporaryDirectory(prefix="db-",dir=scratch_parent) as td:
                scratch=pathlib.Path(td)
                db=scratch/"fresh.pbyte"
                _, create = run(out,"create",[cli,"create",db,profile]+(["--material-bounds"] if material else []),scratch)
                imported, imp = run(out,"import",[cli,"import",db,source],scratch)
                assert imported["committed"] == expected, imported
                stats, reopen = run(out,"stats",[cli,"stats",db],scratch)
                assert stats["records"]==expected and stats["profile"]["profile"]==profile and stats["profile"]["material_bounds"]==material
                arm.update(build_seconds=create["seconds"]+imp["seconds"],peak_build_rss_kib=max(create["peak_rss_kib"],imp["peak_rss_kib"]),
                           size_bytes=tree_bytes(scratch),allocated_bytes=stats["allocated_bytes"],profile=stats["profile"],native_stats_seconds=reopen["seconds"])
                verified,_=run(out,"native-verify",[cli,"verify",db],scratch)
                assert verified["verified"]==expected, verified
                v,_=run(out,"logical-verify",[bridge,"--json","verify",source,db],scratch)
                assert v["equal"] and v["source_records"]==v["destination_records"]==expected
                assert v["source_digest"]==v["destination_digest"]==reference_digest
                assert v["policy"]=="strict" and v["permitted_losses"]["records"]==v["permitted_losses"]["fields"]==0
                b,_=run(out,"read",[bridge,"--json","benchmark",db,"--runs",str(a.runs)],scratch)
                assert b["reference_records"]==expected and b["reference_digest"]==reference_digest
                native = [l for l in b["lanes"] if l["driver"]=="plybyte-native"]
                assert len(native)==1 and native[0]["status"]=="valid"
                assert all(l["status"]=="unavailable" for l in b["lanes"] if l["driver"]!="plybyte-native")
                q,_=run(out,"queries",[bridge,"--json","query-benchmark", db,
                          "--player",config["player"],"--since-year",str(config["since_year"]),
                          "--position-fen",config["position_fen"],"--page-size",str(config["page_size"]),
                          "--membership-limit",str(config["membership_limit"]),"--runs",str(a.runs)],scratch)
                assert len(q["cases"])==len(oracle["cases"])
                for x,y in zip(q["cases"], oracle["cases"]):
                    assert x["operation"]==y["operation"] and x["status"]=="valid" and x["full_membership_verified"]
                    for field in ("expected_count","observed_count","verified_sequence_membership_sha256","expected_explorer_sha256","observed_explorer_sha256"):
                        assert x[field]==y[field],(x["operation"],field)
                    assert x["expected_membership_sha256"]==x["observed_membership_sha256"]
                arm.update(status="valid",query_preparation_seconds=q["preparation_seconds"],
                           queries=[{k:x[k] for k in ("operation","observed_count","verified_sequence_membership_sha256","median_count_or_statistics_seconds","median_first_page_seconds","trials")} for x in q["cases"]],
                           native_read=native[0])
        except Exception as exc:
            arm["reason"]=traceback.format_exc()
            if shutil.disk_usage(scratch_parent).free < FLOOR: report["stopped"]="free-space guard"; break
        finally:
            save(out/"summary.json",arm)
    report["source_unchanged"]=sha(source)==baseline["source_sha256"]
    assert report["source_unchanged"]
    save(output/"summary.json",report)
    print(output)
    print(json.dumps({k: {"status": v["status"], "reason":v.get("reason"),"build_seconds":v.get("build_seconds"),"size_bytes":v.get("size_bytes")} for k,v in report["profiles"].items()},indent=2))
    return 0 if len(report["profiles"])==len(a.profile or PROFILES) and all(v["status"]=="valid" for v in report["profiles"].values()) else 2
if __name__=="__main__": raise SystemExit(main())
