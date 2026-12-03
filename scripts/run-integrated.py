#!/usr/bin/env python3
"""Run explicit, oracle-gated pairs on one host. Registration is lab-only."""
import argparse,hashlib,json,pathlib,re,shutil,subprocess,sys

def sha(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def main():
    p=argparse.ArgumentParser()
    p.add_argument("--plan",type=pathlib.Path,required=True)
    p.add_argument("--corpus",type=pathlib.Path,required=True)
    p.add_argument("--registrations",type=pathlib.Path,required=True)
    p.add_argument("--output",type=pathlib.Path,required=True)
    a=p.parse_args()
    plan=json.loads(a.plan.read_text()); spec=json.loads(a.registrations.read_text())
    if plan["version"]!=1 or spec["version"]!=1:raise SystemExit("unsupported matrix version")
    corpus_sha=sha(a.corpus)
    if plan["canonical_sha256"]!=corpus_sha:raise SystemExit("corpus identity differs from plan")
    plan_sha=sha(a.plan)
    cases={c["id"]:c for c in plan["cases"]}
    engines=spec["engines"];a.output.mkdir(parents=True,exist_ok=False)
    results=[];seen=set()
    for pair in spec["pairs"]:
        label=pair["id"]
        if not re.fullmatch(r"[a-zA-Z0-9_-]+",label) or label in seen:raise ValueError("invalid/duplicate pair id")
        seen.add(label)
        left,right=(engines[pair[k]] for k in ("baseline","candidate"))
        mode=pair["mode"]
        if mode=="storage":
            if left["index"]!="none" or right["index"]!="none":raise ValueError("storage comparison requires no index")
        elif mode=="index":
            if left["storage"]!=right["storage"]:raise ValueError("index comparison must hold storage constant")
            for key in ("storage_revision","storage_config"):
                if not left.get(key) or left.get(key)!=right.get(key):raise ValueError("index comparison must hold "+key+" constant")
        elif mode!="combined":raise ValueError("unknown comparison mode")
        case=cases[pair["case"]]
        metric=pair["metric"]
        if metric not in ("full-query","first-page","first-page-total","deep-page","aggregate","retrieval"):
            raise ValueError("unsupported metric")
        if (metric=="retrieval")!=(case["kind"]=="retrieval"):raise ValueError("metric/case mismatch")
        if metric=="aggregate" and case["query"]["position"] is None:raise ValueError("aggregate requires position")
        if metric=="deep-page" and case.get("deep_offset") is None:raise ValueError("deep page unavailable")
        threads=pair.get("threads",1)
        cache_state=pair.get("cache_state","warm")
        timeout=pair.get("timeout_seconds",300)
        if type(timeout) is not int or not 1<=timeout<=900:raise ValueError("invalid candidate timeout")
        if type(threads) is not int or threads<1:raise ValueError("invalid worker count")
        output=a.output/(label+".json")
        context={"corpus":str(a.corpus.resolve()),"plan":str(a.plan.resolve()),"case":case["id"],"metric":metric,
                 "corpus_sha256":corpus_sha,"plan_sha256":plan_sha,"threads":threads,"cache_state":cache_state,"scratch":str((a.output/(label+"-scratch")).resolve())}
        command=[sys.executable,str(pathlib.Path(__file__).with_name("paired-bench.py")),"--corpus-sha256",corpus_sha,
                 "--workload",case["id"]+":"+metric,"--output",str(output),"--expected-digest",case["expected_result_sha256"],
                 "--plan-sha256",plan_sha,"--case-id",case["id"],"--metric",metric,"--expected-timed-digest",case["timed_result_sha256"][metric],"--threads",str(threads),"--cache-state",cache_state,"--timeout",str(timeout)]
        for role,engine in (("baseline",left),("candidate",right)):
            revision=engine["revision"]
            if not re.fullmatch(r"[0-9a-f]{40}",revision):raise ValueError("full executable revision required")
            command.extend(["--"+role,engine["executable"],"--"+role+"-revision",revision,
                            "--"+role+"-implementation",engine["storage"]+"+"+engine["index"]])
            # Each arm gets independent scratch; build/open/reset policy belongs to its executable.
            for arg in engine["args"]:
                command.append("--"+role+"-arg="+arg.format(**dict(context,scratch=context["scratch"]+"-"+role)))
        proc=subprocess.run(command)
        # Both paths are generated under the exclusively created output directory.
        # Never follow symlinks or remove an arbitrary registration-provided path.
        for role in ("baseline","candidate"):
            scratch=pathlib.Path(context["scratch"]+"-"+role)
            if scratch.is_dir() and not scratch.is_symlink():
                shutil.rmtree(scratch)
        summary=json.loads(output.with_suffix(".summary.json").read_text()) if output.with_suffix(".summary.json").exists() else {}
        required=pair.get("required",True)
        if type(required) is not bool:raise ValueError("required must be boolean")
        results.append({"required":required,"id":label,"mode":mode,"case":case["id"],"metric":metric,"baseline":pair["baseline"],"candidate":pair["candidate"],
                        "exit":proc.returncode,"summary":summary})
    comparable=[r for r in results if r["summary"].get("comparable") is True and not r["exit"]]
    unsupported=[r for r in results if r["summary"].get("status_counts",{}).get("unsupported",0)>0]
    required_incomplete=[r["id"] for r in results if r["required"] and r not in comparable]
    coverage={"registered":len(results),"comparable":len(comparable),"unsupported":len(unsupported),
              "required_incomplete":required_incomplete}
    (a.output/"matrix-summary.json").write_text(json.dumps({"corpus_sha256":corpus_sha,"plan_sha256":plan_sha,"coverage":coverage,"pairs":results},indent=2)+"\n")
    if not results or required_incomplete or any(r["exit"] for r in results):raise SystemExit("matrix failed, incomplete or empty; evidence retained")
if __name__=="__main__":main()
