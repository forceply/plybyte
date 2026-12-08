#!/usr/bin/env python3
"""Exact-baseline warm explorer comparison, with A/A control and raw samples.
Hosted runner evidence is diagnostic, never a zero-regression certification."""
import hashlib,json,pathlib,random,statistics,subprocess,sys,os
root=pathlib.Path(sys.argv[1])
fixture=pathlib.Path(sys.argv[2])
n=int(sys.argv[3])
repetitions=int(os.environ.get('PAIR_REPETITIONS','30'))
preset=sys.argv[4]
out=pathlib.Path(sys.argv[5])
def sha(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
bins={'A':root/'baseline','A2':root/'baseline','B':root/'candidate'}
def run(arm,*args):
    return json.loads(subprocess.check_output([str(bins[arm]),*map(str,args)],text=True))
build=run('A','create',fixture,n,preset)
before=sha(fixture)
rng=random.Random(int(os.environ.get("PAIR_SEED","730840")))
report={'qualification':'hosted diagnostic; no acceptance from overlap with parity','build':build,'fixture_sha256':before,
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
        for _ in range(repetitions):
            order=list(bins);rng.shuffle(order)
            for arm in order:
                r=run(arm,'bench',fixture,n,case,view,'optimized')
                assert identity==r['identity'],(case,view,arm)
                samples[arm].append(r)
        aa=[b['ns']/a['ns'] for a,b in zip(samples['A'],samples['A2'])]
        ba=[b['ns']/a['ns'] for a,b in zip(samples['A'],samples['B'])]
        # Bootstrap matched process-block ratios, not the correlated calls
        # within one process. No equivalence conclusion from overlap with 1.
        def interval(ratios):
            boot_rng=random.Random(96401)
            vals=sorted(statistics.median(boot_rng.choices(ratios,k=len(ratios))) for _ in range(5000))
            return [vals[125],vals[4875]]
        row={'aa_ci95':interval(aa),'ba_ci95':interval(ba),'case':case,'view':view,'identity':identity,'samples':samples,
             'aa_median_ratio':statistics.median(aa),'ba_median_ratio':statistics.median(ba),
             'median_ns':{k:statistics.median(x['ns'] for x in v) for k,v in samples.items()}}
        report['cells'].append(row)
        out.write_text(json.dumps(report,indent=2))
        print(case,view,row['median_ns'],flush=True)
assert before==sha(fixture)
report['complete']=True
report['flags']=[(c['case'],c['view']) for c in report['cells'] if c['ba_ci95'][0]>1]
report['inconclusive']=[(c['case'],c['view']) for c in report['cells'] if c['ba_ci95'][0]<=1<c['ba_ci95'][1]]
out.write_text(json.dumps(report,indent=2))
