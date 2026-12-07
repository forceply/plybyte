#!/usr/bin/env python3
"""Exact-baseline warm explorer comparison, with A/A control and raw samples.
Hosted runner evidence is diagnostic, never a zero-regression certification."""
import hashlib,json,pathlib,random,statistics,subprocess,sys
root=pathlib.Path(sys.argv[1])
fixture=pathlib.Path(sys.argv[2])
n=int(sys.argv[3])
preset=sys.argv[4]
out=pathlib.Path(sys.argv[5])
def sha(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
bins={'A':root/'baseline','A2':root/'baseline','B':root/'candidate'}
def run(arm,*args):
    return json.loads(subprocess.check_output([str(bins[arm]),*map(str,args)],text=True))
build=run('A','create',fixture,n,preset)
before=sha(fixture)
rng=random.Random(730840)
report={'qualification':'diagnostic; dedicated runner and full matrix required','build':build,'fixture_sha256':before,
        'binary_sha256':{k:sha(v) for k,v in bins.items()},'cells':[]}
out.write_text(json.dumps(report,indent=2))
for case in ('root','e4','either','both','or-control','not-control'):
    for view in ('rows','counted','next'):
        if view=='next' and case in ('or-control','not-control'):continue
        samples={k:[] for k in bins}
        identity=None
        # Initial warmup independent of the measured samples.
        for arm in bins:
            r=run(arm,'bench',fixture,n,case,view,'optimized')
            if identity is None:identity=r['identity']
            assert identity==r['identity']
        for _ in range(30 if n<=100000 else 10):
            order=list(bins);rng.shuffle(order)
            for arm in order:
                r=run(arm,'bench',fixture,n,case,view,'optimized')
                assert identity==r['identity'],(case,view,arm)
                samples[arm].append(r)
        aa=[b['ns']/a['ns'] for a,b in zip(samples['A'],samples['A2'])]
        ba=[b['ns']/a['ns'] for a,b in zip(samples['A'],samples['B'])]
        row={'case':case,'view':view,'identity':identity,'samples':samples,
             'aa_median_ratio':statistics.median(aa),'ba_median_ratio':statistics.median(ba),
             'median_ns':{k:statistics.median(x['ns'] for x in v) for k,v in samples.items()}}
        report['cells'].append(row)
        out.write_text(json.dumps(report,indent=2))
        print(case,view,row['median_ns'],flush=True)
assert before==sha(fixture)
report['complete']=True
out.write_text(json.dumps(report,indent=2))
