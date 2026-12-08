#!/usr/bin/env python3
"""Exact-baseline warm explorer comparison, with A/A control and raw samples.
Hosted runner evidence is diagnostic, never a zero-regression certification."""
import hashlib,json,pathlib,random,statistics,subprocess,sys,os,tempfile
root=pathlib.Path(sys.argv[1])
fixture=pathlib.Path(sys.argv[2])
n=int(sys.argv[3])
repetitions=int(os.environ.get('PAIR_REPETITIONS','30'))
preset=sys.argv[4]
out=pathlib.Path(sys.argv[5])
def sha(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
bins={'A':root/'baseline','A2':root/'baseline','R':root/'rebuild','P':root/'previous','B':root/'candidate','B2':root/'candidate'}
slot_dir=tempfile.TemporaryDirectory(prefix='opening-pair-')
slot=pathlib.Path(slot_dir.name)/'worker'
def run(arm,*args):
    slot.unlink(missing_ok=True)
    slot.symlink_to(bins[arm].resolve())
    return json.loads(subprocess.check_output(['taskset','-c',str(min(os.sched_getaffinity(0))),str(slot),*map(str,args)],text=True))
build=run('B','create',fixture,n,preset)
before=sha(fixture)
rng=random.Random(int(os.environ.get("PAIR_SEED","730840")))
cpus=sorted(os.sched_getaffinity(0))
report={'qualification':'hosted paired gate; no acceptance from overlap with parity','normalized_executable_path':True,'build':build,'fixture_sha256':before,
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
        # All arms use the same frozen candidate-created common-domain database. Compare the
        # independently rebuilt baseline, previous pre-codec revision,
        # and the duplicate candidate against their own controls.
        ratios={k:[b['ns']/a['ns'] for a,b in zip(samples['A'],v)] for k,v in samples.items()}
        ratios['B2_vs_B']=[b['ns']/a['ns'] for a,b in zip(samples['B'],samples['B2'])]
        ratios['B_vs_P']=[b['ns']/a['ns'] for a,b in zip(samples['P'],samples['B'])]
        row['attribution']={k:{'median':statistics.median(v),'ci95':interval(v)} for k,v in ratios.items()}
        report['cells'].append(row)
        out.write_text(json.dumps(report,indent=2))
        print(case,view,row['median_ns'],flush=True)
assert before==sha(fixture)
report['cpu_affinity']=[min(cpus)]
report['complete']=True
report['flags']=[(c['case'],c['view']) for c in report['cells'] if c['ba_ci95'][0]>1]
report['inconclusive']=[(c['case'],c['view']) for c in report['cells'] if c['ba_ci95'][0]<=1<c['ba_ci95'][1]]
out.write_text(json.dumps(report,indent=2))

# Never interpret interval overlap as demonstrated equivalence. A positive
# interval against either incumbent remains an explicit failing gate.
report['previous_flags']=[(c['case'],c['view']) for c in report['cells'] if c['attribution']['B_vs_P']['ci95'][0]>1]
out.write_text(json.dumps(report,indent=2))
if report['flags'] or report['previous_flags']:
    raise SystemExit("Unresolved opening latency flags")
