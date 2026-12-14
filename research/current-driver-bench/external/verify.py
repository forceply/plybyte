#!/usr/bin/env python3
import pathlib,json,statistics,sys
p=pathlib.Path(sys.argv[1]);oracle=json.loads((p/'oracle.json').read_text())
summary={}
for f in sorted(p.glob('*.result.json')):
    r=json.loads(f.read_text())
    for k,v in r['results'].items():
        assert k in oracle and v['output']==oracle[k],(f,k,v['output'],oracle[k])
        assert len(v['samples_ns'])==15 and all(isinstance(n,int) and n>=0 for n in v['samples_ns'])
    summary[r['engine']]={k:statistics.median(v['samples_ns'])/1e6 for k,v in r['results'].items()}
assert len(summary)>=3,summary
(p/'summary.json').write_text(json.dumps(summary,indent=2)+'\n')
print(json.dumps(summary,indent=2))
