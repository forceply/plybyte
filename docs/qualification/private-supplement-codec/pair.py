import random,subprocess,json,statistics as s
from pathlib import Path
rng=random.Random(668291)
arms={'A':('A','A'),'A2':('A','A'),'B':('B','B'),'B-old':('B','A')}
out=[]
for kind in ['bare','scalar','rich']:
    for mode in ['retrieve','page','count']:
        samples={a:[] for a in arms}
        for i in range(15):
            order=list(arms);rng.shuffle(order)
            for arm in order:
                exe,fixture=arms[arm]
                row=json.loads(subprocess.check_output(['taskset','-c','3','./'+exe,mode,fixture+'-'+kind+'.pb',kind,'5000'],text=True))
                samples[arm].append(row)
            assert len({samples[a][-1]['matches'] for a in arms})==1
        stats={}
        for arm,rows in samples.items():
            ratios=[b['ns']/a['ns'] for a,b in zip(samples['A'],rows)]
            bs=sorted(s.median(rng.choices(ratios,k=len(ratios))) for _ in range(3000))
            stats[arm]={'median_ns':s.median(r['ns'] for r in rows),'ratio':s.median(ratios),'ci95':[bs[75],bs[2925]]}
        out.append(dict(kind=kind,mode=mode,cpu=3,stats=stats,samples=samples))
        Path('pair.json').write_text(json.dumps(out,indent=2)+'\n')
        print(kind,mode,stats,flush=True)
