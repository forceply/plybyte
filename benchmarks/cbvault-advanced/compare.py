#!/usr/bin/env python3
"""Independent public-fixture membership oracle + pinned CBVault comparator.

Python chess is a test-only external oracle, never a PlyByte dependency.
The native fixture is verified before export; ordinal mapping is permitted
only for the manifest's equivalent, dense live-game corpora. No private data.
"""
import argparse, hashlib, json, os, pathlib, subprocess, tempfile, time
import chess
import chess.pgn

ROOT=pathlib.Path(__file__).resolve().parents[2]
CASES=json.loads(pathlib.Path(__file__).with_name("cases.json").read_text())
PIN=json.loads(pathlib.Path(__file__).with_name("baseline.json").read_text())

def men(text):
    result=[]
    for word in text.replace(","," ").split():
        if len(word)<3 or len(word)%2!=1 or word[0].lower() not in "pnbrqkx":
            raise ValueError("invalid fragment")
        for i in range(1,len(word),2):
            result.append((chess.parse_square(word[i:i+2]),word[0].isupper(),word[0].lower()))
    return result

def compile_case(q):
    boards=[men(q.get(k,"")) for k in ("look","or","exclude")]
    if not any(boards) or len({x[0] for x in boards[0]})!=len(boards[0]):
        raise ValueError("empty or duplicate required square")
    first,last,length=q.get("first",1),q.get("last",40),q.get("length",1)
    if not 1<=first<=last<=65535 or not 1<=length<=65535:
        raise ValueError("invalid window")
    mirror=q.get("mirror","")
    if mirror not in ("","h","v","hv") or q.get("numbering","fen") not in ("fen","relative"):
        raise ValueError("invalid numbering or mirror")
    # Independent coordinate transformation of query squares, not bitboards.
    orientations=[]
    for rank_flip in (False,True):
        for file_flip in (False,True):
            if rank_flip and "h" not in mirror or file_flip and "v" not in mirror:
                continue
            orientations.append([[(
                chess.square(7-chess.square_file(s) if file_flip else chess.square_file(s),
                             7-chess.square_rank(s) if rank_flip else chess.square_rank(s)),
                not c if rank_flip else c,r) for s,c,r in b] for b in boards])
    return (first,last,length,orientations)

def holds(board,orientations):
    def one(item):
        square,color,role=item
        p=board.piece_at(square)
        return p is not None and p.color==color and (role=="x" or p.symbol().lower()==role)
    return any(all(map(one,req)) and (not either or any(map(one,either)))
               and not any(map(one,banned)) for req,either,banned in orientations)

def eligible(game,q):
    # Only verified public live-game PGN fixture here. Analysis scope needs
    # distinct native synthetic fixtures; never infer it from missing tags.
    if q.get("records","games")=="analysis": return False
    if "elo_min" in q:
        try: ratings=[int(game.headers[x]) for x in ("WhiteElo","BlackElo")]
        except (KeyError,ValueError):return False
        if min(ratings)<q["elo_min"]:return False
    if "result" in q and game.headers.get("Result")!={"1/2":"1/2-1/2"}[q["result"]]:return False
    if q.get("ending")=="mate" and not game.end().board().is_checkmate():return False
    return True

def matches(game,case,compiled):
    if not eligible(game,case):return False
    first,last,length,orientations=compiled
    board=game.board()
    label=board.fullmove_number if case.get("numbering","fen")=="fen" else 1
    def count(position,move,run):
        return run+1 if first<=move<=last and holds(position,orientations) else 0
    # Initial board counted exactly once on a shared path. Children inherit
    # the parent run, not the completed sibling's state.
    initial=count(board,label,0)
    if initial>=length:return True
    pending=[(game,board,label,initial)]
    while pending:
        node,b,next_label,run=pending.pop()
        if next_label>last:continue
        children=node.variations if case.get("variations",False) else node.variations[:1]
        for child in children:
            move=child.move
            if move!=chess.Move.null() and move not in b.legal_moves:raise ValueError("illegal PGN move")
            after=b.copy(stack=False);after.push(move)
            current=count(after,next_label,run)
            if current>=length:return True
            pending.append((child,after,min(65535,next_label+int(b.turn==chess.BLACK)),current))
    return False

def args(q):
    out=[]
    for k,flag in (("look","look-for"),("or","or"),("exclude","exclude"),("first","first-move"),("last","last-move"),("length","length"),("mirror","mirror"),("numbering","move-numbering"),("records","records")):
        if k in q:out += ["--"+flag,str(q[k])]
    if q.get("variations"):out += ["--include-variations"]
    if "elo_min" in q:out += ["--elo",str(q["elo_min"])+"-","--elo-mode","both"]
    if "result" in q or "ending" in q:out += ["--result",q.get("result",q.get("ending"))]
    return out

def sha_file(p):
    with open(p,"rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()

def id_sha(ids):
    h=hashlib.sha256()
    for i in ids:h.update(i.to_bytes(8,"little"))
    return h.hexdigest()

def native(cli,db,q,workers,mode,limit=0):
    cmd=[str(cli),"search",str(db),*args(q),"--threads",str(workers),"--ids-only","--limit",str(limit),"--json"]
    if mode=="positioned":cmd.append("--no-mmap")
    env={k:v for k,v in os.environ.items() if k not in ("CBVAULT_NO_MMAP","CBVAULT_MMAP")}
    start=time.perf_counter_ns()
    p=subprocess.run(cmd,check=True,capture_output=True,text=True,encoding="utf-8",env=env)
    wall=time.perf_counter_ns()-start
    data=json.loads(p.stdout);ids=data.pop("ids")
    if not data["complete"] or data["failed"]!=0 or any(x>=y for x,y in zip(ids,ids[1:])):raise ValueError(data)
    if len(ids)!=(min(data["matches"],limit) if limit else data["matches"]):raise ValueError("wrong output count")
    return ids,dict(data,wall_ns=wall)

def oracle(pgn,n):
    compiled=[compile_case(q) for q in CASES]
    ids=[[] for _ in CASES];count=0
    with pgn.open(encoding="utf-8") as f:
        while (game:=chess.pgn.read_game(f)) is not None:
            count+=1
            if game.errors or not game.board().is_valid():raise ValueError(f"bad game {count}")
            for q,c,found in zip(CASES,compiled,ids):
                if matches(game,q,c):found.append(count)
    if count!=n:raise ValueError(f"corpus count mismatch: {count} != {n}")
    return ids

def main():
    p=argparse.ArgumentParser()
    p.add_argument("--cli",type=pathlib.Path,required=True)
    p.add_argument("--native",type=pathlib.Path,required=True)
    p.add_argument("--tier",choices=("smoke","rich","standard","scale"),default="smoke")
    p.add_argument("--out",type=pathlib.Path,required=True)
    p.add_argument("--reps",type=int,default=3)
    p.add_argument("--oracle",action="store_true",help="full independent replay; mandatory for smoke")
    p.add_argument("--case",action="append",choices=[q["id"] for q in CASES])
    p.add_argument("--mode",action="append",choices=("mapped","positioned"))
    p.add_argument("--workers",action="append",type=int,choices=(1,4))
    p.add_argument("--format",action="append",choices=("cbh","2cbh"))
    a=p.parse_args()
    if a.reps<3 or a.tier=="smoke" and not a.oracle:p.error("need >=3 reps and smoke oracle")
    a.out.mkdir(parents=True,exist_ok=False)
    m=json.loads((ROOT/"benchmarks/upstream/native-manifest.json").read_text())["tiers"][a.tier]
    for name,v in m["members"].items():
        f=a.native/name
        if f.stat().st_size!=v["bytes"] or sha_file(f)!=v["sha256"]:raise ValueError("member mismatch "+name)
    dbs=[a.native/(m["stem"]+"."+ext) for ext in ("cbh","2cbh") if (a.native/(m["stem"]+"."+ext)).exists()]
    if a.format:dbs=[d for d in dbs if d.suffix[1:] in a.format]
    if not dbs:raise ValueError("no native database")
    n=m["games"]
    if any(m["slots"][db.suffix[1:]]-int(db.suffix==".2cbh")!=n for db in dbs):
        raise ValueError("dense ordinal mapping not established")
    # Independently verify that public live game physical IDs are dense.
    # Never project PGN ordinals onto a database with holes or analysis records.
    for db in dbs:
        live,stats=native(a.cli,db,{"records":"games"},4,"mapped")
        if stats["records"]!=n or len(live)!=n or any(i!=v for i,v in enumerate(live,1)):
            raise ValueError("live-record ordinal mapping mismatch")
        analysis,_=native(a.cli,db,{"records":"analysis"},4,"mapped")
        if analysis:raise ValueError("analysis records require explicit record-aware mapping")
    expected=None
    if a.oracle:
        # Never leave full source PGN in evidence, even on failure.
        with tempfile.TemporaryDirectory(prefix="plybyte-cbvault-oracle-") as tmp:
            pgn=pathlib.Path(tmp)/"oracle.pgn"
            subprocess.run([str(a.cli),"pgn",str(dbs[0]),str(pgn),"--threads","4"],check=True)
            if sha_file(pgn)!=m["export_sha256"][dbs[0].suffix[1:]]:raise ValueError("export hash mismatch")
            expected=oracle(pgn,n)
    report={"baseline":PIN,"baseline_executable_sha256":sha_file(a.cli),"tier":a.tier,"games":n,"source_archive_sha256":m["sha256"],"case_registry_sha256":sha_file(pathlib.Path(__file__).with_name("cases.json")),"oracle":"complete independent python-chess PGN replay" if expected is not None else "cross-format/mode determinism only; independent oracle outstanding","cases":[]}
    def checkpoint():
        (a.out/"report.json").write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    for index,q in enumerate(CASES):
        if a.case and q["id"] not in a.case:continue
        want=expected[index] if expected is not None else None
        results=[]
        for db in dbs:
            for mode in (a.mode or ("mapped","positioned")):
                for workers in (a.workers or (1,4)):
                    samples=[]
                    for rep in range(-1,a.reps):
                        ids,stats=native(a.cli,db,q,workers,mode)
                        if stats["records"]!=n or any(not 1<=i<=n for i in ids):raise ValueError("physical ID range")
                        if want is None:want=ids
                        if ids!=want:raise ValueError(f"membership mismatch {q['id']} {db.suffix} {mode} {workers}")
                        if rep>=0:samples.append(stats)
                    page,page_stats=native(a.cli,db,q,workers,mode,25)
                    if page!=want[:25] or page_stats["matches"]!=len(want):raise ValueError("page mismatch")
                    results.append({"format":db.suffix,"mode":mode,"workers":workers,"samples":samples,"counted_first_page":page_stats})
        report["cases"].append({"id":q["id"],"matches":len(want),"ids_sha256_u64le":id_sha(want),"results":results})
        checkpoint();print(q["id"],len(want),flush=True)
    # No performance claim against PlyByte until its separate adapter has
    # matched the same exact identities and equivalent operation semantics.
    report["passed"]=True;checkpoint()
if __name__=="__main__":main()
