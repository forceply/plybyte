#!/usr/bin/env python3
"""Bounded multiprocess acceptance on a private public-corpus database."""
import json,pathlib,subprocess,sys,tempfile,time,statistics
if len(sys.argv) not in (5,6):
    raise ValueError("reader-helper cli source evidence [writer-helper]")
exe,cli,source,out=map(pathlib.Path,sys.argv[1:5])
exe=exe.resolve();cli=cli.resolve();out=out.resolve();out.mkdir(parents=True,exist_ok=True)
writer_exe=pathlib.Path(sys.argv[5]).resolve() if len(sys.argv)==6 else exe
def run(*args):
    return json.loads(subprocess.check_output([str(x) for x in args],text=True))
def percentile(xs,p):
    xs=sorted(xs);return xs[min(len(xs)-1,int(p*len(xs)))]
with tempfile.TemporaryDirectory(prefix="plybyte-mp-") as d:
    root=pathlib.Path(d);db=root/"test.pbyte"
    run(cli,"create",db,"balanced");run(cli,"import",db,source)
    starts=root/"starts.json";starts.write_text('["Standard"]')
    run(cli,"opening-cache",db,starts)
    before=run(cli,"stats",db)
    procs=[]
    def spawn(mode):
        log=out/(f"{mode}-{len(procs)}.stderr.txt")
        with log.open("w") as f:
            p=subprocess.Popen([str(writer_exe if mode=="writer" else exe),mode,str(db),str(root)],stdout=subprocess.PIPE,stderr=f,text=True)
        procs.append((p,log));return p
    def wait_file(name,deadline=45):
        t=time.monotonic()+deadline
        while not (root/name).exists():
            for p,log in procs:
                if p.poll() not in (None,0):
                    stdout=p.stdout.read()
                    raise RuntimeError((name,p.args,p.returncode,stdout,log.read_text()))
            if time.monotonic()>=t:
                raise TimeoutError((name,[(p.args,p.poll(),log.read_text()) for p,log in procs]))
            time.sleep(.025)
    def collect(p):
        stdout,_=p.communicate(timeout=120)
        log=next(log for child,log in procs if child is p)
        assert p.returncode==0,(p.args,p.returncode,log.read_text(),stdout)
        return json.loads(stdout)
    try:
        held=spawn("hold");wait_file("held.json")
        readers=[spawn("reader") for _ in range(4)]
        for reader in readers:wait_file(f"reader-{reader.pid}.ready")
        writer=spawn("writer");wait_file("first-commit")
        stale=run(exe,"stale",db,root)
        cancelled=run(exe,"cancel",db,root)
        w=collect(writer)
        (root/"release").touch();(root/"stop").touch()
        old=collect(held);reads=[collect(p) for p in readers]
        assert all(r["read_us"] for r in reads)
        assert old["old_reader_unchanged"] and stale["stale_writer_rejected"] and cancelled["cancelled"]
        after=run(cli,"stats",db)
        assert after["records"]==before["records"]+96
        assert run(cli,"verify",db)["verified"]==after["records"]
        assert after["opening_cache_positions"]==1
        # Compare cached results after the whole trace to a forced fallback.
        opening=run(cli,"opening",db);run(cli,"opening-cache",db,"clear")
        assert run(cli,"opening",db)==opening
        compact=root/"compact.pbyte";run(cli,"compact",db,compact)
        assert run(cli,"verify",compact)["verified"]==after["records"]
        rr=[n for r in reads for n in r["read_us"]]
        report={"complete":True,"before":before,"after":after,"held":old,"writer":w,"readers":reads,"stale":stale,"cancel":cancelled,"read_median_us":statistics.median(rr),"read_p95_us":percentile(rr,.95),"write_median_us":statistics.median(w["write_us"]),"write_p95_us":percentile(w["write_us"],.95),"compacted_bytes":compact.stat().st_size}
        (out/"report.json").write_text(json.dumps(report,indent=2)+"\n")
    finally:
        (root/"release").touch();(root/"stop").touch()
        for p,log in procs:
            if p.poll() is None:p.kill()
            p.wait()
            if p.returncode and log.exists():print(p.args,log.read_text(),file=sys.stderr)
