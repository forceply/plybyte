"""P2-only paired read-strategy qualification, not P0's integration registry."""
import json,pathlib,subprocess,sys
rev=subprocess.check_output(["git","rev-parse","HEAD"],text=True).strip()
exe=str(pathlib.Path("crates/plybyte-sealed-experiment/target/release/examples/plan_screen").resolve())
engines={k:{"storage":"packed-"+k,"index":"none","revision":rev,"executable":exe,
            "args":["{corpus}","{plan}","{case}","{metric}","{scratch}","{corpus_sha256}","{plan_sha256}",k]}
         for k in ("legacy","buffered")}
pairs=[]
for case,metric in [("game-random","retrieval"),("metadata-complex","first-page-total"),("metadata-year-descending","deep-page")]:
    pairs.append({"id":case+"-"+metric,"mode":"storage","baseline":"legacy","candidate":"buffered","case":case,"metric":metric})
pathlib.Path(sys.argv[1]).write_text(json.dumps({"version":1,"engines":engines,"pairs":pairs},indent=2)+"\n")
