#!/usr/bin/env python3
"""Compare P0's independent evaluator with upstream synthetic reference results.
Input is the pinned public CI artifact's controlled-position-fixture directory,
not any proprietary dataset. The upstream reference is a cross-check, not a
substitute for P0 independent full-corpus membership verification.
"""
import argparse, json, pathlib
import chess.pgn
from compare import compile_case, matches, sha_file
def convert(flags):
    names={"--look-for":"look","--or":"or","--exclude":"exclude","--mirror":"mirror","--first-move":"first","--last-move":"last","--length":"length","--move-numbering":"numbering"}
    q={};it=iter(flags)
    for flag in it:
        if flag=="--include-variations":q["variations"]=True
        elif flag in names:
            val=next(it);q[names[flag]]=int(val) if flag in ("--first-move","--last-move","--length") else val
        else:raise ValueError("unhandled upstream fixture flag "+flag)
    return q
def main():
    p=argparse.ArgumentParser();p.add_argument("fixture",type=pathlib.Path);p.add_argument("out",type=pathlib.Path)
    a=p.parse_args();pg=a.fixture/"controlled.pgn";ref=a.fixture/"expected.json";games=[]
    with pg.open(encoding="utf-8") as f:
        while (g:=chess.pgn.read_game(f)) is not None:
            if g.errors or not g.board().is_valid():raise ValueError("invalid synthetic fixture")
            games.append(g)
    cases=[]
    for name,record in json.loads(ref.read_text(encoding="utf-8")).items():
        q=convert(record["args"]);c=compile_case(q)
        actual=[g.headers["Event"] for g in games if matches(g,q,c)]
        if actual!=record["matches"]:raise ValueError(f"{name}: {actual} != {record['matches']}")
        cases.append({"id":name,"matches":actual})
    result={"source_run":47241618143,"source_revision":"671014d1dadbc18db6394af23eacc5f0f615ceeb","pgn_sha256":sha_file(pg),"expected_sha256":sha_file(ref),"games":len(games),"checks":len(cases),"passed":True,"cases":cases}
    a.out.write_text(json.dumps(result,indent=2)+"\n",encoding="utf-8");print(f"{len(cases)}/{len(cases)} exact synthetic memberships; {len(games)} games")
if __name__=="__main__":main()
