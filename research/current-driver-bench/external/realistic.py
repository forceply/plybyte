#!/usr/bin/env python3
"""Derive a public realistic-mainline comparison corpus from the verified CBH export.

Use independent python-chess legal replay. Include standard-start games with
unique tested root/e4 piece placement and side occurrences, with e4 occurring
within the indexed 16-ply window when present. This prevents comparing
occurrence counts or partial indexing against exact game membership.
Preserve game mainlines; remove comments/variations and normalize event
and round labels to known selectivity. This is a derived corpus, not raw CBH
and not an annotated-file compression comparison.
"""
import chess,chess.pgn,sys,pathlib,json,collections
source=pathlib.Path(sys.argv[1]);out=pathlib.Path(sys.argv[2]);out.mkdir(parents=True,exist_ok=True)
root=chess.Board()
e4=root.copy();e4.push_san("e4")
keys=[(b.board_fen(),b.turn) for b in (root,e4)]
oracle={k:[0,[]] for k in ["all","event","root","e4"]}
skips=collections.Counter();seen=0;count=0;plies=0
def add(k,i):
    oracle[k][0]+=1
    if len(oracle[k][1])<25:oracle[k][1].append(i)
with source.open(encoding="utf-8",errors="strict") as f,(out/"common.pgn").open("w",encoding="utf-8") as dst:
    while (g:=chess.pgn.read_game(f)) is not None:
        seen+=1
        b=g.board()
        if g.errors or b.chess960 or b.fen()!=root.fen():
            skips["nonstandard_or_parse_error"]+=1;continue
        hits=[[],[]];moves=list(g.mainline_moves())
        # Official SCID comparison is limited to ordinary legal mainlines;
        # python-chess also accepts analysis null moves, which are not an
        # equivalent input contract for all comparator engines.
        if any(m == chess.Move.null() for m in moves):
            skips["analysis_null_move"]+=1;continue
        for ply,m in enumerate([None]+moves):
            if m is not None:b.push(m)
            key=(b.board_fen(),b.turn)
            for j,k in enumerate(keys):
                if key==k:
                    if b.castling_rights!=root.castling_rights or b.has_legal_en_passant():
                        hits[j].append(-1)
                    else:hits[j].append(ply)
        if hits[0]!=[0] or len(hits[1])>1 or any(not 0<x<min(16,len(moves)) for x in hits[1]):
            skips["non_equivalent_position_occurrences"]+=1;continue
        if not moves:
            skips["empty"]+=1;continue
        count+=1;plies+=len(moves)
        g.headers["Event"]=f"Event{(count-1)%20:02d}"
        g.headers["Round"]=str((count-1)%100+1)
        for key in ("FEN","SetUp","Variant"):
            g.headers.pop(key,None)
        dst.write(g.accept(chess.pgn.StringExporter(headers=True,variations=False,comments=False))+"\n\n")
        add("all",count);add("root",count)
        if g.headers["Event"]=="Event07":add("event",count)
        if hits[1]:add("e4",count)
assert count>=seen*0.9 and count>0,(count,seen,skips)
(out/"oracle.json").write_text(json.dumps(oracle,indent=2)+"\n")
(out/"derivation.json").write_text(json.dumps({"source_games":seen,"included_games":count,"mainline_plies":plies,"excluded":dict(skips),"projection":"standard legal mainlines, normalized event/round, no comments or variations","position_contract":"root/e4 unique occurrences, e4 with a continuation before the 16-ply index boundary"},indent=2)+"\n")
