#!/usr/bin/env python3
"""Same-runner paired complete native query timings and exact membership."""
import argparse,ast,hashlib,json,pathlib,statistics,struct,subprocess
p=argparse.ArgumentParser()
for k in ("before","after","database","output"):p.add_argument("--"+k,type=pathlib.Path,required=True)
p.add_argument("--synthetic",action="store_true")
p.add_argument("--direct-only",action="store_true")
p.add_argument("--active",type=pathlib.Path)
p.add_argument("--reps",type=int,default=9)
p.add_argument("--rounds",type=int,default=3)
a=p.parse_args()
cases=[("initial","Pe2",1),("opening","Pe4",40),("knight","Nf3",10),("queenside-pawn","Pc4",40),("rare-combination","Pc4 Pg3",40),("negative","Kh8",10)] if a.synthetic else [("initial","Pe2",1),("rare-bishop","Bh7",40),("opening","Pe4",40),("strict","Nf3",10),("joker","Xc4",40)]
report={"synthetic":a.synthetic,"reps_per_round":a.reps,"rounds":a.rounds,"rows":[],"complete":False}
def run(exe,q,workers):
    _,look,last=q
    out=subprocess.check_output([str(exe),str(a.database),str(a.reps),str(workers),look,str(last)],text=True)
    r={}
    for line in out.splitlines():
        key,val=line.split("=",1)
        if key=="ids":r[key]=ast.literal_eval(val)
        elif key=="work":r[key]=val
        else:r.setdefault(key,[]).append(int(val))
    return r
for i,q in enumerate(cases):
    for workers in (1,4):
        collected={"before":[],"after":[]};rounds=[];expected=None;work=None
        if not a.direct_only:collected["static"]=[]
        if a.active:
            collected["active"]=[]
            if not a.direct_only:collected["active_static"]=[]
        for rep in range(a.rounds):
            order=[("before",a.before),("after",a.after)]
            if a.active:order.append(("active",a.active))
            n=(i+workers+rep)%len(order);order=order[n:]+order[:n]
            x={k:run(exe,q,workers) for k,exe in order}
            assert x["before"]["ids"]==x["after"]["ids"] and x["before"]["work"]==x["after"]["work"]
            if a.active:assert x["active"]["ids"]==x["before"]["ids"] and x["active"]["work"]==x["before"]["work"]
            ids=x["before"]["ids"]
            if expected is None:expected=ids;work=x["before"]["work"]
            assert ids==expected and x["before"]["work"]==work
            assert len(ids)==len(set(ids)) and ids==sorted(ids)
            samples={k:x[k]["direct"] for k in x}
            if not a.direct_only:samples["static"]=x["after"]["static"]
            if a.active and not a.direct_only:samples["active_static"]=x["active"]["static"]
            assert all(len(v)==a.reps for v in samples.values())
            for k,v in samples.items():collected[k].extend(v)
            rounds.append({"order":[k for k,_ in order],"median_ns":{k:statistics.median(v) for k,v in samples.items()}})
        row={"case":q[0],"look":q[1],"last":q[2],"workers":workers,"matches":len(expected),"ids_sha256_u32le":hashlib.sha256(b"".join(struct.pack("<I",v) for v in expected)).hexdigest(),"work":work,"samples":collected,"rounds":rounds}
        row["median_ns"]={k:statistics.median(v) for k,v in collected.items()}
        report["rows"].append(row);print(row["case"],workers,row["matches"],row["median_ns"],flush=True)
report["complete"]=True
a.output.parent.mkdir(parents=True,exist_ok=True);a.output.write_text(json.dumps(report,indent=2)+"\n")
