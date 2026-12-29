#!/usr/bin/env python3
"""No sampled parity: full logical SHA and complete typed query projections."""
import json,pathlib,statistics,sys
p=pathlib.Path(sys.argv[1]); rows=[json.loads(x.read_text()) for x in sorted(p.glob('[0-9]-*.json'))]
assert len(rows) in (2,4); a=rows[0]
assert all(r['records']==a['records'] and r['logical_sha256']==a['logical_sha256'] and r['query_sha256']==a['query_sha256'] and r['query_outputs']==a['query_outputs'] for r in rows)
if (p/'rollback.json').exists():
    r=json.loads((p/'rollback.json').read_text()); assert all(r[k] is True for k in ('cancel_before','cancel_during','reopen_rollback','retry_verified')) and r['logical_sha256']==a['logical_sha256']
summary={'records':a['records'],'logical_sha256':a['logical_sha256'],'query_sha256':a['query_sha256'],'timings':{}}
for mode in ('staged','direct'):
    arm=[r for r in rows if r['mode']==mode]; assert len(arm)==len(rows)//2
    summary['timings'][mode]={'create_import_build_ns':statistics.median(sum(r[k] for k in ('create_ns','import_ns','index_ns')) for r in arm), 'ready_verified_compact_ns':statistics.median(sum(r[k] for k in ('create_ns','import_ns','index_ns','verify_ns','compact_ns')) for r in arm),'compact_bytes':statistics.median(r['compact_bytes'] for r in arm),'peak_scratch_bytes':max(r['peak_scratch_bytes'] for r in arm),'reopen_verify_ns':statistics.median(r['reopen_verify_ns'] for r in arm)}
summary['direct_over_staged_ready_ratio']=summary['timings']['direct']['ready_verified_compact_ns']/summary['timings']['staged']['ready_verified_compact_ns']
(p/'summary.json').write_text(json.dumps(summary,indent=2)+'\n');print(json.dumps(summary))
