#!/usr/bin/env python3
"""Reweight P1 raw observation means; not a new benchmark or telemetry."""
import json,pathlib,statistics
root=pathlib.Path(__file__).resolve().parents[2]
evidence=root/"research/transactional-storage/results/paired-sqlite-lmdb-25k"
ops={
"point":"point_read_decode","compound":"indexed_query_compound","player":"indexed_query_exact_player","dedup":"exact_duplicate_detection",
"insert":"single_insert","header":"header_edit","mainline":"mainline_edit","annotation":"nested_annotation_edit","delete":"delete","batch":"batch_import_500"}
profiles={
"professional":{"write_fraction":.05,"read_mix":{"point":.65,"compound":.20,"player":.10,"dedup":.05},"write_mix":{"annotation":.60,"header":.20,"mainline":.10,"insert":.10}},
"personal":{"write_fraction":.20,"read_mix":{"point":.80,"compound":.10,"player":.05,"dedup":.05},"write_mix":{"annotation":.40,"header":.20,"mainline":.15,"insert":.15,"delete":.10}},
"editing":{"write_fraction":.50,"read_mix":{"point":.50,"compound":.20,"player":.10,"dedup":.20},"write_mix":{"header":.25,"annotation":.25,"mainline":.20,"delete":.15,"insert":.10,"batch":.05}},
"reference":{"write_fraction":.01,"read_mix":{"point":.60,"compound":.30,"player":.10},"write_mix":{"batch":1.0}}}
data={}
for engine in ["sqlite-optimized+idx","lmdb+idx"]:
    data[engine]=[]
    for i in range(5):
        raw=json.loads((evidence/f"pair-{i}-{engine}.jsonl").read_text())["metrics"]
        data[engine].append({k:statistics.mean(raw[v]["raw_ns"]) for k,v in ops.items()})
def estimate(mix,means):return sum(w*means[k] for k,w in mix.items())
def compare(r,w,f):
    values={}
    for e,runs in data.items():
        values[e]=[(1-f)*estimate(r,m)+f*estimate(w,m) for m in runs]
    sql,lm=values.values()
    # 1000 actions: ns/action * 1000 / 1e9 -> seconds
    return {"sqlite_seconds_per_1000":statistics.median(sql)/1e6,"lmdb_seconds_per_1000":statistics.median(lm)/1e6,
            "lmdb_saved_seconds_per_1000":statistics.median([a-b for a,b in zip(sql,lm)])/1e6,
            "paired_ratio":statistics.median([a/b for a,b in zip(sql,lm)])}
result={"source":"P1 five local paired editor runs, recorded raw arithmetic means. Counterfactual independent operation mix; no concurrency, think time, position queries, typed SQL baseline, cache correlation or new measured trace. A batch is one action.","profiles":{},"sensitivity":[]}
for name,v in profiles.items():
    assert abs(sum(v["read_mix"].values())-1)<1e-9 and abs(sum(v["write_mix"].values())-1)<1e-9
    result["profiles"][name]={**v,**compare(v["read_mix"],v["write_mix"],v["write_fraction"])}
for f in [.01,.05,.10,.20,.30,.50,.70,.90]:
    for q in [0,.001,.005,.01,.025,.05,.10,.20,.40]:
        result["sensitivity"].append({"write_fraction":f,"compound_fraction_of_reads":q,**compare({"point":1-q,"compound":q},profiles["personal"]["write_mix"],f)})
print(json.dumps(result,indent=2))
