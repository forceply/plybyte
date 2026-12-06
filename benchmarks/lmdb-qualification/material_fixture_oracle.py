#!/usr/bin/env python3
import json,pathlib,runpy,sys
import chess
import chess.pgn
root=pathlib.Path(sys.argv[1]);fixture=pathlib.Path(sys.argv[2]);out=pathlib.Path(sys.argv[3])
oracle=runpy.run_path(str(root/"scripts/bench-corpus/material-oracle.py"))
cases={k:v for k,v in oracle["CASES"].items() if "--look-for" not in v}
for flag in ("doubled","passed","connected","isolated","backward"):
    for color in ("white","black"):
        cases[f"no_{color}_{flag}"]=[f"--{color}-pawns",f"!{flag}"]
cases["late_early_boundary"]=["--white-material","P1","--material-last","10"]
cases["null_persistence"]=["--white-material","P8","--material-length","4","--material-last","2"]
cases["empty"]=[]
out.mkdir(parents=True,exist_ok=True)
(out/"cases.json").write_text(json.dumps(cases,indent=2)+"\n")
games=[]
with fixture.open() as f:
    while (g:=chess.pgn.read_game(f)) is not None:
        assert not g.errors and g.board().is_valid(),g.errors
        games.append(g)
assert len(games)==14
def word(board,move):
    if move is None:return None
    if not move:return 0xffff
    u=board.uci(move,chess960=True)
    return chess.parse_square(u[:2])|(chess.parse_square(u[2:4])<<6)|(((move.promotion or 1)-1)<<12)
rows=[]
for name,args in sorted(cases.items()):
    compiled=oracle["compile_material"](args)
    q=compiled[0];last=int(q.get("--material-last",999));length=int(q.get("--material-length",1))
    hits={}
    for id,g in enumerate(games,1):
        board=g.board();initial=1 if q.get("--move-numbering")=="relative" else board.fullmove_number
        black=int(board.turn==chess.BLACK);run=0;result=[]
        moves=list(g.mainline_moves())
        for ply in range(len(moves)+1):
            label=initial if ply==0 else initial+(ply-1+black)//2
            move=moves[ply] if ply<len(moves) else None
            run=run+1 if label<=last and oracle["holds"](board,compiled) else 0
            if run>=length:result.append([id,ply,word(board,move)])
            if move is not None:
                assert move==chess.Move.null() or move in board.legal_moves
                board.push(move)
        hits[id]=result
    for scope in ("Games","Analysis","GamesAndAnalysis"):
        for occ in ("FirstPerGame","All"):
            eligible=[i for i in hits if i!=3 and (scope=="GamesAndAnalysis" or (i==2)==(scope=="Analysis"))]
            selected=[v for i in eligible for v in (hits[i][:1] if occ=="FirstPerGame" else hits[i])]
            rows.append({"case":name,"scope":scope,"occurrences":occ,"identity":{"matches":len({v[0] for v in selected}),"hits":selected}})
(out/"expected.json").write_text(json.dumps({"rows":rows,"imported":14,"analysis":[2],"deleted":[3]},indent=2)+"\n")
