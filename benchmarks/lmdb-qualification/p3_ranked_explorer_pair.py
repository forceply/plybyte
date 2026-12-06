#!/usr/bin/env python3
"""One generated, frozen public fixture; three exact source revisions and
the current same-code no-candidate control. All requested pages have an
independent arithmetic oracle in the Rust harness."""
import hashlib,json,pathlib,statistics,subprocess,sys
def sha(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
root=pathlib.Path(sys.argv[1])
fixture=pathlib.Path(sys.argv[2])
n=int(sys.argv[3]);preset=sys.argv[4]
arms={'df341fb':root/'df341fb','a3cc8ac':root/'a3cc8ac',
      'control':root/'candidate','optimized':root/'candidate'}
def run(arm,*args):
    return json.loads(subprocess.check_output([str(arms[arm]),*map(str,args)],text=True))
build=run('optimized','create',fixture,n,preset)
before=sha(fixture)
rows=[]
for case in ('root','e4','either','both','or-control','not-control'):
    for view in ('rows','counted','next'):
        if view=='next' and case in ('or-control','not-control'):continue
        samples={k:[] for k in arms}
        identity=None
        for rep in range(5):
            order=list(arms)
            for arm in order[rep%len(order):]+order[:rep%len(order)]:
                r=run(arm,'bench',fixture,n,case,view,arm)
                if identity is None:identity=r['identity']
                assert identity==r['identity'],(case,view,arm)
                samples[arm].append(r)
        row={'case':case,'view':view,'identity':identity,
             'medians_ns':{k:statistics.median(x['ns'] for x in v) for k,v in samples.items()},
             'samples':samples}
        rows.append(row)
        print(case,view,row['medians_ns'],file=sys.stderr,flush=True)
full=[]
for case in ('either','both'):
    result={k:run(k,'bench',fixture,n,case,'full',k) for k in arms}
    assert len({(x['rows'],x['sha256']) for x in result.values()})==1
    full.append(result)
assert before==sha(fixture)
print(json.dumps({'complete':True,'build':build,'fixture_sha256':before,
                  'binary_sha256':{k:sha(v) for k,v in arms.items()},
                  'rows':rows,'full_membership':full},indent=2))
