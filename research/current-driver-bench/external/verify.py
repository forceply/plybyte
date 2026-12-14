#!/usr/bin/env python3
import pathlib,json,statistics,sys
p=pathlib.Path(sys.argv[1]);oracle=json.loads((p/'oracle.json').read_text())
summary={}
micro={}
# Keep a partial report on infrastructure failures, but never mark it qualified.
for f in sorted(p.glob('*.result.json')):
    if f.stat().st_size==0:
        print(f'missing result: {f.name}', file=sys.stderr)
        continue
    r=json.loads(f.read_text())
    for k,v in r['results'].items():
        assert k in oracle and v['output']==oracle[k],(f,k,v['output'],oracle[k])
        assert len(v['samples_ns'])==15 and all(isinstance(n,int) and n>=0 for n in v['samples_ns'])
    summary[r['engine']]={k:statistics.median(v['samples_ns'])/1e6 for k,v in r['results'].items()}
    if 'micro' in r:
        micro[r['engine']]={}
        for k,v in r['micro'].items():
            expected=oracle['all'] if k.endswith('page') else oracle['all'][0]
            assert v['output']==expected,(f,k,v['output'],expected)
            assert v['batch']==1024 and len(v['batch_samples_ns'])==30
            assert all(isinstance(n,int) and n>0 for n in v['batch_samples_ns'])
            micro[r['engine']][k]=statistics.median(v['batch_samples_ns'])/v['batch']

(p/'summary.json').write_text(json.dumps(summary,indent=2)+'\n')
(p/'micro-summary-ns.json').write_text(json.dumps(micro,indent=2)+'\n')
print(json.dumps(summary,indent=2))
assert len(summary)>=3,summary
