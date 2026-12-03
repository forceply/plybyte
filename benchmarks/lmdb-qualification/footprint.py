#!/usr/bin/env python3
"""Reconcile actual page counts, not estimates of the whole production schema."""
import json,pathlib,statistics,sys
root=pathlib.Path(sys.argv[1])
identity=json.loads((root/"identity.json").read_text())
oracle=json.loads((root/"oracle.json").read_text())
games=identity["record_count"];plies=identity["mainline_plies"];occ=oracle["mainline_occurrences"]
def rows(r):
    return [json.loads(s) for s in r["verify_compact"]["stdout"].splitlines() if s.startswith("{")]
def report(r):
    page=next(x["db_page"] for x in rows(r) if "db_page" in x)
    tables={x["table"]:{**{k:x[k] for k in ("branch","leaf","overflow","entries")},"bytes":page*sum(x[k] for k in ("branch","leaf","overflow"))} for x in rows(r) if "table" in x}
    n=r["compacted_bytes"]
    residual=n-sum(x["bytes"] for x in tables.values())
    assert residual>=0
    return {"version":r["version"],"layout":r["layout"],"config":r.get("config"),"pagesize":page,"bytes":n,"bytes_per_game":n/games,"bytes_per_ply":n/plies,"bytes_per_occurrence":n/occ,"tables":tables,"residual_bytes":residual}
results=[report(r) for r in json.loads((root/"results/screen.json").read_text()) if r["pair"]==0 and r["version"]=="1.0.3" and r["page"]==4096 and r["append"]==1]
v=next(x for x in results if x["layout"]=="split-list");unique=v["tables"]["list"]["entries"];index=v["tables"]["list"]["bytes"]
a=json.loads((root/"adaptive/adaptive.json").read_text())
for r in a:
    if r["pair"]==0 and r["version"]=="1.0.3":
        # Older adaptive probe did not emit the four game table page stats;
        # leave their bytes in the residual, not falsely attributed to free space.
        results.append(report(r))
out={"corpus":identity,"occurrences":occ,"unique_positions":unique,"index_bytes_per_unique_position":index/unique,"index_bytes_per_occurrence":index/occ,"logical_exact_key_bytes":unique*40,"results":results,"limits":"Mainline corpus only. No production entity dictionaries, metadata indexes or cached opening aggregates. Table stats include page headers and slack; residual is not measured fragmentation or free space. Adaptive historical output omits game tables. Named DB stats and nested duplicate pages may not be exhaustive."}
print(json.dumps(out,indent=2))
