#!/usr/bin/env python3
"""Inventory normal/build dependency licenses and retained upstream texts.
This is evidence for owner review, not a legal compliance certification.
"""
import argparse,json,pathlib,subprocess,hashlib
p=argparse.ArgumentParser()
p.add_argument("manifest",type=pathlib.Path)
p.add_argument("output",type=pathlib.Path)
p.add_argument("--features",default="")
a=p.parse_args()
manifest=a.manifest.resolve()
cmd=["cargo","metadata","--locked","--format-version","1","--manifest-path",str(manifest)]
if a.features:cmd+=["--features",a.features]
data=json.loads(subprocess.check_output(cmd))
packages={x["id"]:x for x in data["packages"]}
roots=[x["id"] for x in packages.values() if pathlib.Path(x["manifest_path"]).resolve()==manifest]
assert len(roots)==1
nodes={x["id"]:x for x in data["resolve"]["nodes"]}
seen=set();pending=roots.copy()
while pending:
    id=pending.pop()
    if id in seen:continue
    seen.add(id)
    pending.extend(d["pkg"] for d in nodes[id]["deps"] if any(k["kind"]!="dev" for k in d["dep_kinds"]))
root=pathlib.Path(__file__).resolve().parents[1]
rows=[];texts={}
for id in sorted(seen,key=lambda x:(packages[x]["name"],packages[x]["version"],x)):
    x=packages[id];path=pathlib.Path(x["manifest_path"]).parent
    files=[f for f in path.iterdir() if f.is_file() and f.name.upper().startswith(("LICENSE","LICENCE","COPYING","NOTICE"))]
    if x.get("license_file"):
        f=path/pathlib.Path(x["license_file"])
        if f.is_file() and f not in files:files.append(f)
    if not files and x["source"] is None and x["name"].startswith("plybyte") and x["license"]=="MIT":
        files=[root/"LICENSE"]
    row={"name":x["name"],"version":x["version"],"source":x["source"],"license":x["license"],"texts":[]}
    for f in sorted(set(files)):
        b=f.read_bytes()
        if len(b)>1024*1024:raise ValueError(f"license text size limit: {f}")
        h=hashlib.sha256(b).hexdigest()
        texts.setdefault(h,b.decode("utf-8",errors="replace"))
        row["texts"].append({"name":f.name,"sha256":h})
    assert row["license"] or row["texts"],row
    rows.append(row)
a.output.mkdir(parents=True,exist_ok=True)
(a.output/"dependency-licenses.json").write_text(json.dumps({"scope":"normal/build reachable dependencies; target-inclusive conservative inventory","packages":rows,"without_local_text":[x["name"]+" "+x["version"] for x in rows if not x["texts"]]},indent=2)+"\n",encoding="utf-8")
with (a.output/"THIRD-PARTY-LICENSES.txt").open("w",encoding="utf-8") as f:
    f.write("PlyByte developer preview — dependency notices\nExact native source notices and licenses are included separately.\n")
    for x in rows:
        f.write(f"\n{x['name']} {x['version']}: {x['license'] or 'see license file'}\n")
        for t in x["texts"]:f.write(f"  {t['name']} SHA256 {t['sha256']}\n")
        if not x["texts"]:f.write("  No local license text found; review upstream source before publication.\n")
    for h,text in sorted(texts.items()):f.write(f"\n--- license text SHA256 {h} ---\n{text}\n")
print("dependency notices",len(rows),"unique texts",len(texts),"missing local text",sum(not x["texts"] for x in rows))
