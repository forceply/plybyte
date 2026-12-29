#!/usr/bin/env python3
"""Verify exact same physical source page/headers/cursor and paired timing evidence."""
import json, math, pathlib, statistics, sys
root=pathlib.Path(sys.argv[1]); report={}
for build in sorted(root.glob('*-build.json')):
    profile=build.name.removesuffix('-build.json')
    setup=json.loads(build.read_text()); result={}
    for block in range(1,5):
        base, cand=(json.loads((root/f'{profile}-{block}-{arm}.json').read_text()) for arm in ['baseline','candidate'])
        assert base['records']==cand['records']==setup['records']
        assert len(base['cells'])==len(cand['cells'])==10
        for a,b in zip(base['cells'],cand['cells']):
            assert all(a[k]==b[k] for k in ['label','ids','total','more','digest']), (a,b)
            assert len(a['samples_ns'])==len(b['samples_ns'])==7
            if a['label']=='either_known_counted': assert a['total']>0
            if a['label']=='either_broad_counted': assert a['total']>20
            if a['label']=='either_absent_free': assert a['ids']==[] and not a['more']
            r=result.setdefault(a['label'],{'digest':a['digest'],'total':a['total'],'baseline_ns':[],'candidate_ns':[],'pairs':[],'baseline_eligible':a['eligible_headers'],'candidate_eligible':b['eligible_headers']})
            assert r['digest']==a['digest'] and r['total']==a['total']
            r['baseline_ns']+=a['samples_ns']; r['candidate_ns']+=b['samples_ns']
            r['pairs'].append(statistics.median(b['samples_ns'])/statistics.median(a['samples_ns']))
    for label,r in result.items():
        r['paired_geo_ratio']=math.exp(statistics.mean(map(math.log,r['pairs'])))
        r['median_ratio']=statistics.median(r['candidate_ns'])/statistics.median(r['baseline_ns'])
        p95=lambda v:sorted(v)[math.ceil(.95*len(v))-1]
        r['p95_ratio']=p95(r['candidate_ns'])/p95(r['baseline_ns'])
        if label in ['either_absent_free','either_known_counted','either_broad_counted','either_broad_next_counted']:
            assert r['paired_geo_ratio']<.80, (profile,label,r)
    report[profile]={'build':setup,'cells':result}
assert report
(root/'summary.json').write_text(json.dumps(report,indent=2)+'\n')
for profile,p in report.items():
    print(profile,[(k,round(v['paired_geo_ratio'],4),round(v['p95_ratio'],4)) for k,v in p['cells'].items()])
