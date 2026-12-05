"""Run physical access comparison on a verified public PlyByte chess corpus."""
import argparse, hashlib, json, pathlib, subprocess, time, statistics
HERE=pathlib.Path(__file__).resolve().parent
ROOT=HERE.parents[1]
def sha(path):
    with path.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def main():
    p=argparse.ArgumentParser()
    p.add_argument("--tier",choices=("smoke","rich","standard","scale"),required=True)
    p.add_argument("--cli",type=pathlib.Path,required=True)
    p.add_argument("--driver",type=pathlib.Path,required=True)
    p.add_argument("--batch-driver",type=pathlib.Path)
    p.add_argument("--corpus",type=pathlib.Path,required=True)
    p.add_argument("--scratch",type=pathlib.Path,required=True)
    p.add_argument("--output",type=pathlib.Path,required=True)
    a=p.parse_args()
    a.output.mkdir(parents=True,exist_ok=True);a.scratch.mkdir(parents=True,exist_ok=False)
    m=json.loads((ROOT/"benchmarks/upstream/native-manifest.json").read_text())["tiers"][a.tier]
    assert json.loads((a.corpus/"verified.json").read_text())==m["members"]
    n=m["games"]
    source=a.corpus/"native"/(m["stem"]+".2cbh")
    db=a.scratch/"advanced.pb"
    def call(label,*args):
        t=time.perf_counter_ns()
        with (a.output/(label+".json")).open("w") as out:
            subprocess.run([str(a.cli.resolve()),*map(str,args)],stdout=out,check=True,timeout=10000)
        return json.loads((a.output/(label+".json")).read_text()),time.perf_counter_ns()-t
    runtime=subprocess.check_output([str(a.cli.resolve()),"contract"],text=True)
    assert "native LMDB 1.0.3" in runtime
    call("create","create",db,"advanced")
    imported,import_ns=call("import","import",db,source)
    assert imported["committed"]==n,imported
    before,_=call("stats-before","stats",db)
    assert before["records"]==n and before["indexes"]["advanced_search"]
    # Same public API semantic result before and after read-only low-level
    # measurements; this is not an end-to-end alternative query implementation.
    fragment_before,fragment_ns=call("fragment-before","fragment",db,"Pd4",1,40,25)
    game_before,get_ns=call("get-before","get",db,1)
    source_hash=sha(db)
    with (a.output/"driver.jsonl").open("w") as f:
        subprocess.run([str(a.driver.resolve()),str(db),str(n)],stdout=f,check=True,timeout=7200)
    if a.batch_driver:
        with (a.output/"batch.jsonl").open("w") as f:
            subprocess.run([str(a.batch_driver.resolve()),str(db),str(n)],stdout=f,check=True,timeout=7200)
    assert sha(db)==source_hash,"read-only benchmark modified the source"
    after,_=call("stats-after","stats",db)
    fragment_after,_=call("fragment-after","fragment",db,"Pd4",1,40,25)
    game_after,_=call("get-after","get",db,1)
    assert before==after and fragment_before==fragment_after and game_before==game_after
    rows=[json.loads(x) for x in (a.output/"driver.jsonl").read_text().splitlines()]
    assert len(rows)==57
    tables={}
    for table in ("headers","moves","fragment-summary"):
        ver=next(x for x in rows if x["table"]==table and x["kind"]=="verification")
        table_rows=[x for x in rows if x["kind"]=="sample" and x["table"]==table]
        arms={}
        for arm in ("heed-bytes","specialized"):
            samples=[x for x in table_rows if x["arm"]==arm]
            assert len(samples)==9
            arms[arm]={"scan_ns_per_row_median":statistics.median(x["scan_ns"]/x["rows"] for x in samples),
                       "lookup_ns_per_attempt_median":statistics.median(x["lookup_ns"]/x["lookups"] for x in samples),
                       "hits":samples[0]["hits"]}
        tables[table]={"verification":ver,"arms":arms}
    report={"runtime":runtime.strip(),"tier":a.tier,"games":n,"source_archive_sha256":m["sha256"],
            "database_sha256":source_hash,"database_bytes":db.stat().st_size,"import_ns":import_ns,
            "public_api_baseline":{"fragment_ns":fragment_ns,"get_ns":get_ns},"tables":tables,
            "read_only_source_unchanged":True,"public_api_results_unchanged":True}
    (a.output/"report.json").write_text(json.dumps(report,indent=2)+"\n")
    print(json.dumps(report,indent=2))
if __name__=="__main__":main()
