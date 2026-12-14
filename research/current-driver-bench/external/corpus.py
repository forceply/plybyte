#!/usr/bin/env python3
"""Independently authored public synthetic corpus and ordinal oracle.
All games use standard starts, legal mainlines, no repeated root/e4 positions.
Eight different opening lines; metadata distribution deliberately uneven."""
import hashlib,json,sys,pathlib
n=int(sys.argv[1]); out=pathlib.Path(sys.argv[2]);out.mkdir(parents=True,exist_ok=True)
lines=[
"1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6",
"1. e4 c5 2. Nf3 d6 3. d4 cxd4 4. Nxd4 Nf6",
"1. d4 d5 2. c4 e6 3. Nc3 Nf6 4. Bg5 Be7",
"1. c4 e5 2. Nc3 Nf6 3. g3 d5 4. cxd5 Nxd5",
"1. e4 e6 2. d4 d5 3. Nc3 Nf6 4. Bg5 Be7",
"1. Nf3 d5 2. g3 c5 3. Bg2 Nc6 4. O-O e5",
"1. d4 Nf6 2. c4 g6 3. Nc3 Bg7 4. e4 d6",
"1. e4 c6 2. d4 d5 3. Nc3 dxe4 4. Nxe4 Bf5",
]
oracle={k:[0,[]] for k in ["all","event","root","e4"]}
def add(k,i):
    oracle[k][0]+=1
    if len(oracle[k][1])<25:oracle[k][1].append(i+1)
with (out/"common.pgn").open("w",encoding="ascii") as f:
    for i in range(n):
        j=i%len(lines);event=f"Event{i%20:02d}"
        f.write(f'[Event "{event}"]\n[Site "City"]\n[Date "2025.01.01"]\n[Round "{i%100+1}"]\n[White "Player{i%10000:05d}, First"]\n[Black "Player{(i*17+9)%10000:05d}, First"]\n[Result "1/2-1/2"]\n[WhiteElo "{2100+i%801}"]\n[BlackElo "{2100+(i*7)%801}"]\n\n{lines[j]} 1/2-1/2\n\n')
        add("all",i);add("root",i)
        if event=="Event07":add("event",i)
        if lines[j].startswith("1. e4 "):add("e4",i)
(out/"oracle.json").write_text(json.dumps(oracle,indent=2)+"\n")
