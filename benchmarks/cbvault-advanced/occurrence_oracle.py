"""Independent ordered occurrence oracle. CBVault compares memberships; it has no occurrence-ID API.
Path pairs represent a replacing variation's local parent ply and sibling ordinal.
Digest bytes: game u64, hit count u64, then ply u32, path length u64, path words u32, next+1 u32 (0=None), all LE.
"""
import chess
import chess.pgn
import hashlib,struct
from compare import CASES,compile_case,eligible,holds

def move_word(b,m):
    if not m:return 65535
    u=b.uci(m,chess960=True)
    return chess.parse_square(u[:2]) | (chess.parse_square(u[2:4])<<6) | ({"n":1,"b":2,"r":3,"q":4}.get(u[4:],0)<<12)

def hits(game,q,c):
    if not eligible(game,q):return
    first,last,length,orientations=c
    b=game.board()
    start=b.fullmove_number if q.get("numbering","fen")=="fen" else 1
    def count(b,label,run):
        return run+1 if first<=label<=last and holds(b,orientations) else 0
    # Traverse each line before its replacing branches, preserving the
    # inherited run at shared roots and emitting a distinct outgoing edge.
    def line(node,b,label,run,path,base,first_child=None):
        branches=[];i=0
        child=first_child
        while True:
            if child is None:
                if not node.variations:
                    if run>=length:yield path,base+i,None
                    break
                child=node.variations[0]
                siblings=node.variations[1:]
            else:
                siblings=[]
            if run>=length:yield path,base+i,move_word(b,child.move)
            if q.get("variations",False):
                for j,alt in enumerate(siblings):
                    branches.append((node,b.copy(stack=False),label,run,path+(i,j),base+i,alt))
            if label>last:break
            old_turn=b.turn
            b.push(child.move)
            run=count(b,label,run)
            label+=int(old_turn==chess.BLACK)
            node=child;child=None;i+=1
        for args in branches:yield from line(*args)
    yield from line(game,b,start,count(b,start,0),(),0)

def digest_hits(h,game,hits):
    h.update(struct.pack("<QQ",game,len(hits)))
    for path,ply,next_word in hits:
        h.update(struct.pack("<IQ",ply,len(path)))
        for v in path:h.update(struct.pack("<I",v))
        h.update(struct.pack("<I",0 if next_word is None else next_word+1))

def oracle(pgn,n,workers):
    width=(n+workers-1)//workers
    ranges=[(i*width+1,min(n,(i+1)*width)) for i in range(workers) if i*width<n]
    compiled=[compile_case(q) for q in CASES]
    counts=[[0]*len(ranges) for _ in CASES]
    digests=[[hashlib.sha256() for _ in ranges] for _ in CASES]
    ids=[[] for _ in CASES]
    i=0
    with pgn.open(encoding="utf-8") as f:
        while (game:=chess.pgn.read_game(f)) is not None:
            i+=1
            if game.errors or not game.board().is_valid():raise ValueError("invalid game")
            k=(i-1)//width
            for j,(q,c) in enumerate(zip(CASES,compiled)):
                found=list(hits(game,q,c))
                if found:
                    digest_hits(digests[j][k],i,found)
                    counts[j][k]+=len(found)
                    ids[j].append(i)
    if i!=n:raise ValueError("wrong oracle count")
    return {q["id"]:{"ids":ids[j],"ranges":[{"lo":lo,"hi":hi,"hits":counts[j][k],"sha256":digests[j][k].hexdigest()} for k,(lo,hi) in enumerate(ranges)]} for j,q in enumerate(CASES)}
