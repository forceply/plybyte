#!/usr/bin/env python3
"""Paired actual native search for independent nonbreaking CBVault kernel."""
import argparse,ast,hashlib,json,pathlib,statistics,struct,subprocess
p=argparse.ArgumentParser()
for k in ("before","after","db","out"):p.add_argument("--"+k,type=pathlib.Path,required=True)
a=p.parse_args()
rows=[]
for name,look,last in [("initial","Pe2",1),("rare","Bh7",40),("opening","Pe4",40),("window","Nf3",10),("joker","Xc4",40)]:
 for workers in (1,4):
  samples={"before":[],"after":[]};want=None
  for rep in range(3):
   for arm in (("before","after") if rep%2==0 else ("after","before")):
    output=subprocess.check_output([str(getattr(a,arm)),str(a.db),"7",str(workers),look,str(last)],text=True)
    ids=None;work=None;ns=[]
    for line in output.splitlines():
     k,v=line.split("=",1)
     if k=="ids":ids=ast.literal_eval(v)
     elif k=="work":work=v
     elif k=="direct":ns.append(int(v))
    assert ids==sorted(set(ids)) and len(ns)==7
    if want is None:want=(ids,work)
    assert (ids,work)==want
    samples[arm].extend(ns)
  rows.append({"case":name,"workers":workers,"matches":len(want[0]),"sha256":hashlib.sha256(b"".join(struct.pack("<I",i) for i in want[0])).hexdigest(),"work":want[1],"samples_ns":samples,"median_ns":{k:statistics.median(v) for k,v in samples.items()}})
  print(rows[-1]["case"],workers,rows[-1]["median_ns"],flush=True)
a.out.write_text(json.dumps({"complete":True,"rows":rows},indent=2)+"\n")
