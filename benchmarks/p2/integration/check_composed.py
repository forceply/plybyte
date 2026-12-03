"""Independent P0 expected full/timed digest gate for P2+P3 paired runs."""
import hashlib,json,pathlib,statistics,sys
plan=json.loads(pathlib.Path(sys.argv[1]).read_text())
cases={c["id"]:c for c in plan["cases"]}
def digest(v):return hashlib.sha256(json.dumps(v,sort_keys=True,separators=(",",":"),allow_nan=False).encode()).hexdigest()
out=[]
# Keep the original index-only pair, and use explicit labels for the
# independent physical-storage comparison with identical index configuration.
base,candidate=("Adaptive","Hybrid")

for name in sys.argv[3:]:
    p=pathlib.Path(name);r=json.loads(p.read_text())
    assert r["canonical_sha256"]==plan["canonical_sha256"]
    for c in r["cases"]:
        oracle=cases[c["case"]]
        c["result_sha256"]=digest(c.pop("result"));c["timed_sha256"]=digest(c.pop("timed_result"))
        assert c["result_sha256"]==oracle["expected_result_sha256"],(r["mode"],c["case"],"full mismatch")
        assert c["timed_sha256"]==oracle["timed_result_sha256"][c["metric"]],(r["mode"],c["case"],"timed mismatch")
        assert len(c["samples_ns"])>=30
        c["median_ns"]=statistics.median(c["samples_ns"])
        c["p95_ns"]=sorted(c["samples_ns"])[(95*len(c["samples_ns"])+99)//100-1]
    out.append(r)
assert len(out)==10
labels={r["mode"] for r in out}
if labels=={"sqlite-optimized","lmdb"}:
    base,candidate="sqlite-optimized","lmdb"
assert labels=={base,candidate}
for i in range(5):
    assert {out[2*i]["mode"],out[2*i+1]["mode"]}=={base,candidate}
summary={}
for c in out[0]["cases"]:
    key=c["case"]
    ratios=[]
    for i in range(5):
        by_mode={r["mode"]:next(x["median_ns"] for x in r["cases"] if x["case"]==key) for r in out[2*i:2*i+2]}
        ratios.append(by_mode[base]/by_mode[candidate])
    summary[key]={"metric":c["metric"],"paired_speedups":ratios,"median_speedup":statistics.median(ratios)}
pathlib.Path(sys.argv[2]).write_text(json.dumps({"baseline":base,"candidate":candidate,"runs":out,"summary":summary},indent=2)+"\n")
