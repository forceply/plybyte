import hashlib,json,pathlib,subprocess,sys,tempfile,unittest
ROOT=pathlib.Path(__file__).resolve().parents[2]
RUNNER=ROOT/"scripts"/"run-integrated.py"
class MatrixTests(unittest.TestCase):
    def test_oracle_and_pair_rules(self):
        with tempfile.TemporaryDirectory() as d:
            p=pathlib.Path(d); corpus=p/"games.jsonl";corpus.write_bytes(b"example\n")
            digest=hashlib.sha256(corpus.read_bytes()).hexdigest()
            expected=hashlib.sha256(b"[1,2]").hexdigest()
            plan=p/"plan.json";plan.write_text(json.dumps({"version":1,"canonical_sha256":digest,"cases":[{"id":"case","kind":"retrieval","expected_result_sha256":expected,"timed_result_sha256":{"retrieval":expected}}]}))
            exe=p/"fake.py";exe.write_text("import sys,json\nprint(json.dumps({'identity':dict(zip(['corpus_sha256','plan_sha256','case_id','metric'],sys.argv[1:5])),'samples_ns':[100]*30,'result':json.loads(sys.argv[5]),'timed_result':json.loads(sys.argv[5])}))\n")
            args=[str(exe),"{corpus_sha256}","{plan_sha256}","{case}","{metric}","[1,2]"]
            engines={k:{"storage":k,"index":"none","revision":"a"*40,"executable":sys.executable,"args":args.copy()} for k in ("a","b")}
            spec={"version":1,"engines":engines,"pairs":[{"id":"pair","baseline":"a","candidate":"b","mode":"storage","case":"case","metric":"retrieval"}]}
            registration=p/"reg.json"
            def run(out):
                registration.write_text(json.dumps(spec))
                return subprocess.run([sys.executable,str(RUNNER),"--plan",str(plan),"--corpus",str(corpus),"--registrations",str(registration),"--output",str(p/out)],cwd=ROOT,capture_output=True,text=True)
            self.assertEqual(run("ok").returncode,0)
            self.assertTrue(json.loads((p/"ok"/"matrix-summary.json").read_text())["pairs"][0]["summary"]["comparable"])
            # Both arms agreeing on wrong result must still fail independent oracle gate.
            for e in engines.values():e["args"][-1]="[2,1]"
            self.assertNotEqual(run("bad").returncode,0)
            self.assertTrue(json.loads((p/"bad"/"matrix-summary.json").read_text())["pairs"][0]["summary"]["semantic_mismatch"])
            # A mandatory unsupported comparison cannot turn the matrix green.
            exe.write_text("import json; print(json.dumps({'status':'unsupported','reason':'fixture'}))")
            self.assertNotEqual(run("unsupported").returncode,0)
            data=json.loads((p/"unsupported"/"matrix-summary.json").read_text())
            self.assertEqual(data["coverage"]["required_incomplete"],["pair"])
            self.assertEqual(data["coverage"]["unsupported"],1)
            spec["pairs"][0]["required"]=False
            self.assertEqual(run("optional").returncode,0)
            spec["pairs"][0]["mode"]="index"
            self.assertNotEqual(run("invalid").returncode,0)
if __name__=="__main__":unittest.main()
