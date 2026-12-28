"""Reject mismatched ordered move streams; raw-word mode is diagnostic only."""
import json, pathlib, statistics, sys
p=pathlib.Path(sys.argv[1])
oracle=json.loads((p/'oracle.json').read_text())
arms={profile:json.loads((p/f'{profile}.replay.json').read_text()) for profile in ('compact','balanced','extended')}
expected=arms['compact']['results']['fast-mainline']['output']
assert expected['records']==oracle['all'][0]
assert expected['moves']==json.loads((p/'derivation.json').read_text())['mainline_plies']
raw=arms['compact']['results']['raw-words']['output']
summary={}
for name,arm in arms.items():
    assert arm['results']['raw-words']['output']==raw
    for mode,rec in arm['results'].items():
        assert rec['output']==(raw if mode=='raw-words' else expected)
        assert len(rec['samples_ns'])==5
        summary[f'{name}/{mode}']=statistics.median(rec['samples_ns'])/1e6
for mode in ('fast-mainline','mainline'):
    rows=[json.loads(l) for l in (p/f'scid-{mode}.replay.jsonl').read_text().splitlines()]
    assert len(rows)==6
    for r in rows:
        assert {k:r[k] for k in expected}==expected,(mode,r,expected)
    summary[f'scid/{mode}']=statistics.median(r['scan_ns'] for r in rows[1:])/1e6
(p/'replay-summary.json').write_text(json.dumps({"ordered_move_output":expected,"median_ms":summary,"physical":{k:v['physical'] for k,v in arms.items()}},indent=2)+'\n')
