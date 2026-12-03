"""Experimental exact move-payload dictionary, preserving every logical game.
Uses bounded SQLite BLOB equality during construction, no hash-only matching.
Not a new format or logical game deduplication. Directly verifies all references.
"""
import argparse, hashlib, json, os, pathlib, random, sqlite3, struct, time, statistics

def source_rows(root):
    manifest=json.loads((root/"manifest.json").read_text())
    for seg in manifest["segments"]:
        p=root/seg["name"]
        with (p/"offsets").open("rb") as idx,(p/"moves").open("rb") as moves:
            last=0
            for _ in range(seg["count"]):
                game,_,end,_=struct.unpack("<QQQQ",idx.read(32))
                if not last<=end<=seg["lengths"][2] or end-last>64*1024*1024:
                    raise ValueError("invalid move range")
                payload=moves.read(end-last)
                if len(payload)!=end-last or len(payload)%2:raise ValueError("bad moves")
                yield game,payload
                last=end
            assert last==seg["lengths"][2]

def add_hash(h,game,payload):
    h.update(struct.pack("<QQ",game,len(payload)));h.update(payload)

def read_word(f,index):
    return struct.unpack("<Q",os.pread(f.fileno(),8,index*8))[0]

def main():
    p=argparse.ArgumentParser();p.add_argument("source",type=pathlib.Path);p.add_argument("out",type=pathlib.Path);a=p.parse_args()
    a.out.mkdir()
    lookup=a.out/"build.sqlite"
    c=sqlite3.connect(lookup)
    c.execute("PRAGMA cache_size=-16384")
    c.execute("PRAGMA journal_mode=DELETE")
    c.execute("CREATE TABLE unique_moves(payload BLOB PRIMARY KEY, ordinal INTEGER NOT NULL) WITHOUT ROWID")
    raw=0;unique_bytes=0;count=0;unique=0;h=hashlib.sha256()
    start=time.perf_counter_ns()
    with (a.out/"dictionary").open("xb") as d,(a.out/"offsets").open("xb") as ix,(a.out/"refs").open("xb") as refs:
        for game,payload in source_rows(a.source):
            raw+=len(payload);count+=1;add_hash(h,game,payload)
            found=c.execute("SELECT ordinal FROM unique_moves WHERE payload=?",(payload,)).fetchone()
            if found is None:
                ordinal=unique;unique+=1
                c.execute("INSERT INTO unique_moves VALUES (?,?)",(payload,ordinal))
                d.write(payload);unique_bytes+=len(payload);ix.write(struct.pack("<Q",unique_bytes))
            else:ordinal=found[0]
            refs.write(struct.pack("<Q",ordinal))
        c.commit()
        for f in (d,ix,refs):f.flush();os.fsync(f.fileno())
    c.close();build_ns=time.perf_counter_ns()-start;lookup_bytes=lookup.stat().st_size
    h2=hashlib.sha256()
    with (a.out/"dictionary").open("rb") as d,(a.out/"offsets").open("rb") as ix,(a.out/"refs").open("rb") as refs:
        def get(i):
            ordinal=read_word(refs,i)
            if ordinal>=unique:raise ValueError("invalid dictionary ordinal")
            lo=read_word(ix,ordinal-1) if ordinal else 0
            hi=read_word(ix,ordinal)
            return os.pread(d.fileno(),hi-lo,lo)
        for i,(game,payload) in enumerate(source_rows(a.source)):
            actual=get(i);assert actual==payload,(i,"payload mismatch");add_hash(h2,game,actual)
        rng=random.Random(20261203)
        samples=[]
        for i in rng.sample(range(count),min(count,128)):
            t=time.perf_counter_ns();get(i);samples.append(time.perf_counter_ns()-t)
    assert h.digest()==h2.digest()
    existing=raw+8*count
    candidate=sum((a.out/k).stat().st_size for k in ("dictionary","offsets","refs"))
    report={"games":count,"unique_move_payloads":unique,"duplicate_move_payloads":count-unique,
            "raw_move_bytes":raw,"unique_move_bytes":unique_bytes,"baseline_moves_plus_offsets_bytes":existing,
            "dictionary_plus_refs_and_offsets_bytes":candidate,"net_bytes_saved":existing-candidate,
            "build_lookup_bytes":lookup_bytes,"build_ns":build_ns,"digest":h.hexdigest(),
            "random_warm_python_median_ns":statistics.median(samples),
            "scope":"exact raw move-payload sharing only; all IDs, headers, starts and annotations remain distinct; not a full database; SQLite scratch excluded from final bytes; no publication protocol"}
    (a.out/"report.json").write_text(json.dumps(report,indent=2)+"\n")
    print(json.dumps(report))
if __name__=="__main__":main()
