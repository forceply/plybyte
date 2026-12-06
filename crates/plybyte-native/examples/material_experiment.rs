//! Same-file comparison of existing material summary proofs; not a public API.
use plybyte_core::*;
use plybyte_index_lab::material_experiment::*;
use plybyte_native::unified_api::UnifiedLab;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    hint::black_box,
    path::Path,
    time::{Duration, Instant},
};
fn side(q: i8, r: i8, m: i8) -> SideMaterial {
    SideMaterial {
        queens: Some(Count::exactly(q)),
        rooks: Some(Count::exactly(r)),
        minors: Some(Count::exactly(m)),
        ..Default::default()
    }
}
fn cases() -> Vec<(&'static str, MaterialQuery)> {
    vec![
        (
            "rook",
            MaterialQuery {
                white: side(0, 1, 0),
                black: side(0, 1, 0),
                ..Default::default()
            },
        ),
        (
            "pawn_end",
            MaterialQuery {
                white: side(0, 0, 0),
                black: side(0, 0, 0),
                ..Default::default()
            },
        ),
        (
            "backward",
            MaterialQuery {
                white: SideMaterial {
                    pawn_flags: PawnFlags {
                        backward: Some(true),
                        ..Default::default()
                    },
                    ..side(0, 0, 0)
                },
                black: side(0, 0, 0),
                ignore_colours: true,
                ..Default::default()
            },
        ),
        (
            "passed",
            MaterialQuery {
                white: SideMaterial {
                    pawn_flags: PawnFlags {
                        passed: Some(true),
                        doubled: Some(false),
                        ..Default::default()
                    },
                    ..Default::default()
                },
                length: 3,
                ..Default::default()
            },
        ),
        (
            "difference",
            MaterialQuery {
                white: SideMaterial {
                    rooks: Some(Count::exactly(2)),
                    ..Default::default()
                },
                black: SideMaterial {
                    rooks: Some(Count::exactly(-1)),
                    pawns: Some(Count::exactly(1)),
                    ..Default::default()
                },
                difference: true,
                ignore_colours: true,
                ..Default::default()
            },
        ),
        (
            "total",
            MaterialQuery {
                white: SideMaterial {
                    queens: Some(Count::exactly(0)),
                    total: Some(Count::exactly(4)),
                    ..Default::default()
                },
                total: true,
                ..Default::default()
            },
        ),
        (
            "early",
            MaterialQuery {
                white: SideMaterial {
                    pawns: Some(Count::exactly(7)),
                    ..Default::default()
                },
                last: 1,
                ..Default::default()
            },
        ),
        (
            "symmetry",
            MaterialQuery {
                symmetric: true,
                both_wings: true,
                length: 5,
                ..Default::default()
            },
        ),
    ]
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args().collect();
    assert_eq!(a.len(), 3);
    let lab = UnifiedLab::open_configured(
        Path::new(&a[1]),
        None,
        true,
        32usize * 1024 * 1024 * 1024,
        Duration::from_secs(1800),
    )?;
    let c = Cancel::default();
    let games = lab.read_with_cancel(&c, |s, _| s.count())?;
    let mut rows = vec![];
    for (name, q) in cases() {
        let q = CompiledMaterial::new(q)?;
        for occ in [Occurrences::FirstPerGame, Occurrences::All] {
            let arms = [
                Plan::UncachedReplay,
                Plan::UncachedSummary,
                Plan::Replay,
                Plan::Summary,
                Plan::Early,
                Plan::Auto,
            ];
            let mut identity = None;
            let mut results = vec![];
            for plan in arms {
                let mut ids = Sha256::new();
                let mut hits = Sha256::new();
                let mut last = 0;
                let mut count = 0u64;
                let d = lab.read_with_cancel(&c, |s, c| {
                    s.material_visit_experimental(
                        &q,
                        &Filter::All,
                        records::RecordScope::Games,
                        occ,
                        plan,
                        true,
                        c,
                        |id, h| {
                            assert!(id.0 > last);
                            last = id.0;
                            ids.update(u32::try_from(id.0).unwrap().to_le_bytes());
                            for v in h {
                                count += 1;
                                hits.update(id.0.to_le_bytes());
                                hits.update(v.ply.to_le_bytes());
                                hits.update(v.next.map_or(65536, u32::from).to_le_bytes());
                                assert!(v.variation.is_empty());
                            }
                            Ok(())
                        },
                    )
                })?;
                let signature = json!({"matches":d.matches,"ids_sha256":format!("{:x}",ids.finalize()),"occurrences":count,"hits_sha256":format!("{:x}",hits.finalize())});
                if let Some(expected) = &identity {
                    assert_eq!(expected, &signature, "{name} {occ:?} {plan:?}");
                } else {
                    identity = Some(signature);
                }
                results.push(json!({"plan":format!("{plan:?}"),"ns":[],"candidates":d.candidates,"bodies":d.bodies,"summaries":d.summaries,"positions":d.work.positions_tested,"moves":d.work.moves_replayed,"predicate_checks":d.work.predicate_checks,"planner_sampled":d.planner_sampled,"planner_possible":d.planner_possible,"direct_ranges":d.direct_ranges,"summary_ranges":d.summary_ranges,"summary_filter_ns":d.summary_filter_ns,"header_ns":d.header_ns,"replay_ns":d.replay_ns}));
            }
            for round in 0..if a[2] == "smoke" { 5 } else { 3 } {
                for i in 0..arms.len() {
                    let j = (round + i) % arms.len();
                    let t = Instant::now();
                    let d = lab.read_with_cancel(&c, |s, c| {
                        s.material_visit_experimental(
                            &q,
                            &Filter::All,
                            records::RecordScope::Games,
                            occ,
                            arms[j],
                            false,
                            c,
                            |id, h| {
                                black_box((id, h));
                                Ok(())
                            },
                        )
                    })?;
                    let ns = t.elapsed().as_nanos() as u64;
                    assert_eq!(
                        d.matches,
                        identity.as_ref().unwrap()["matches"].as_u64().unwrap()
                    );
                    results[j]["ns"].as_array_mut().unwrap().push(json!(ns));
                }
            }
            rows.push(json!({"id":name,"occurrences":format!("{occ:?}"),"identity":identity,"arms":results}));
        }
    }
    lab.close();
    println!("{}", json!({"games":games,"rows":rows,"complete":true}));
    Ok(())
}
