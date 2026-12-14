"""Paired 2x2 shared-execution/portfolio experiment with full Reference control."""
import argparse, hashlib, json, pathlib, random, statistics, subprocess
p=argparse.ArgumentParser()
for k in ('a','b','fixtures','out'): p.add_argument('--'+k,required=True)
p.add_argument('--samples',type=int,default=30)
p.add_argument('--prepared',action='store_true')
p.add_argument('--replay',action='store_true')
a=p.parse_args()
root=pathlib.Path(a.fixtures);out=pathlib.Path(a.out);out.mkdir(exist_ok=True)
arms={
    'A':(a.a,'compact.pb','normal'),
    'A2':(a.a,'compact.pb','normal'),
    'B':(a.a,'hybrid.pb','hybrid'),
    'C':(a.b,'compact.pb','normal'),
    'D':(a.b,'hybrid.pb','hybrid'),
    'R':(a.a,'reference.pb','normal'),
    'R2':(a.b,'reference.pb','normal'),
}
# Compare both layouts under the same candidate executor and observer.
# Prepared mode ignores the observer flag (all rows use canonical preparation).
arms['T']=(a.b,'routed.pb','hybrid-native')
arms['H2']=(a.b,'hybrid.pb','hybrid-native')
if a.prepared: arms['T2']=(a.b,'routed.pb','hybrid-prepared-meta')
rng=random.Random(20261214)
def sha(path):
    with open(path,'rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def run(arm,audit=False):
    exe,db,mode=arms[arm]
    return json.loads(subprocess.check_output([exe,'measure',str(root/db),mode,*(['audit'] if audit else []),*(['prepared'] if a.prepared else []),*(['replay'] if a.replay else [])],text=True))
def logical(result,audit):
    return {r['case']:[r['signature'],r['next']] if audit else r['signature'] for r in result['rows']}
def ci(x,y):
    ratios=[b/a for a,b in zip(x,y)]
    boot=sorted(statistics.median(rng.choices(ratios,k=len(ratios))) for _ in range(3000))
    return [statistics.median(ratios),boot[75],boot[2924]]
files=[root/n for n in ('compact.pb','hybrid.pb','routed.pb','reference.pb')]
before={f.name:sha(f) for f in files}
(out/'identities.json').write_text(json.dumps({'arms':arms,'binaries':{k:sha(v[0]) for k,v in arms.items()},'payloads':before},indent=2))
samples={}
with (out/'raw.jsonl').open('w',buffering=1) as log:
    oracle=None
    selection=None
    for arm in arms:
        r=run(arm,True);log.write(json.dumps({'arm':arm,'audit':True,**r})+'\n')
        if oracle is None:
            oracle=logical(r,True)
            selection=r['selection']
            if a.prepared:
                total=oracle['prepared-root-all'][0][0]
                for name in ('prepared-e4-all','prepared-e4-event','prepared-middle-all','prepared-middle-event'):
                    n=oracle[name][0][0]
                    assert 0<n<total,('degenerate prepared workload',name,n,total)
                assert oracle['prepared-absent-all'][0][0]==0
                assert oracle['prepared-absent-event'][0][0]==0
            elif a.replay:
                assert oracle['middle'][0][1]>0
                assert oracle['combined'][0][1]>0
                assert oracle['negative'][0][1]>0
                assert oracle['or'][0][1]>0
            else:
                total=oracle['all'][0][1]
                for name in ('e4','early','middle','terminal','event','rating','metadata-and','combined'):
                    n=oracle[name][0][1]
                    assert 0<n<total,('degenerate workload',name,n,total)
                assert oracle['absent'][0][1]==0
            assert selection['sample_plies']>=40
            assert len({selection[k] for k in ('early','middle','terminal')})==3
            (out/'selection.json').write_text(json.dumps(selection,indent=2))
        assert r['selection']==selection,('query selection differs',arm)
        assert logical(r,True)==oracle,('first and resumed page / explorer parity',arm)
    (out/'oracle.json').write_text(json.dumps(oracle,indent=2))
    for block in range(a.samples):
        order=list(arms);rng.shuffle(order)
        for arm in order:
            r=run(arm);log.write(json.dumps({'arm':arm,'block':block,**r})+'\n')
            assert r['selection']==selection
            assert logical(r,False)=={k:v[0] for k,v in oracle.items()},(arm,block)
            for row in r['rows']:
                samples.setdefault(row['case'],{}).setdefault(arm,[]).append(row['elapsed_ns']/1e6)
                if a.prepared:samples.setdefault(row['case']+'/prepare',{}).setdefault(arm,[]).append(row['prepare_ns']/1e6)
        print('completed paired block',block+1,flush=True)
        results=[]
        for case,rows in samples.items():
            results.append({'case':case,'median_ms':{k:statistics.median(v) for k,v in rows.items()},
                'paired_ratios_median_ci95':{f'{y}/{x}':ci(rows[x],rows[y]) for x,y in [('A','A2'),('A','B'),('A','C'),('B','D'),('C','D'),('R','D'),('R','R2')]+[('D','H2'),('H2','T'),('R','T'),('R2','T')]+([('T','T2'),('R','T2')] if a.prepared else [])}})
        (out/'summary.json').write_text(json.dumps({'completed_blocks':block+1,'results':results},indent=2))
after={f.name:sha(f) for f in files}
assert after==before,('durable payload changed',before,after)
(out/'payload-verification.json').write_text(json.dumps(after,indent=2))
