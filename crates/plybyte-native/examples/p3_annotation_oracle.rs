//! Qualification of stored logical inventory only, not original ChessBase fidelity.
use chessdb_core_poc::{
    annotation::{
        Attachment, Criterion, Demand, Kind, Placement, Predicate, Scope, Value as AnnValue,
    },
    material::{Count, MaterialCondition},
    query as q,
    text::{fold_into, TextMatch},
    MoveNumbering,
};
use gigachess::{Board, Color, Move, Role};
use plybyte_core::{records::RecordScope, Cancel, Game, GameId, Line};
use plybyte_index_lab::Source;
use plybyte_native::unified_api::UnifiedLab;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{path::Path, time::Instant};
type Any<T> = Result<T, Box<dyn std::error::Error>>;
type Item = (Vec<u32>, Option<u32>, u8, String, u16);
fn owned(line: &Line, path: &mut Vec<u32>, base: u32, items: &mut Vec<Item>) {
    for s in &line.initial_comments {
        items.push((path.clone(), None, 0, s.clone(), 0));
    }
    for (i, n) in line.moves.iter().enumerate() {
        let ply = Some(base + i as u32 + 1);
        for s in &n.annotation.before {
            items.push((path.clone(), ply, 1, s.clone(), 0));
        }
        for s in &n.annotation.after {
            items.push((path.clone(), ply, 2, s.clone(), 0));
        }
        for &v in &n.annotation.nags {
            if v != 0 {
                items.push((path.clone(), ply, 3, String::new(), v));
            }
        }
    }
    for (i, n) in line.moves.iter().enumerate() {
        for (j, l) in n.alternatives.iter().enumerate() {
            path.extend([i as u32, j as u32]);
            owned(l, path, base + i as u32, items);
            path.truncate(path.len() - 2);
        }
    }
}
fn witnesses(
    g: &Game,
    target: &q::ExactPosition,
    material: bool,
) -> plybyte_core::Result<Vec<q::Witness>> {
    let mut b = g.start.board()?;
    let black = u32::from(b.turn() == Color::Black);
    let mut out = Vec::new();
    let mut run_start = None;
    for i in 0..=g.line.moves.len() {
        let ply = i as u32;
        let label = if ply == 0 {
            1
        } else {
            1 + (ply - 1 + black) / 2
        };
        if label > 40 {
            break;
        }
        let next = g.line.moves.get(i).map(|n| n.word);
        let hit = if material {
            b.piece_bb(Color::White, Role::Rook).count_ones() == 1
        } else {
            q::ExactPosition::from_board(&b) == *target
        };
        if hit {
            out.push(q::Witness {
                clause: 0,
                game: chessdb_core_poc::GameId(g.header.id.0),
                variation: vec![],
                ply,
                next,
                start_ply: *run_start.get_or_insert(ply),
            });
        } else {
            run_start = None;
        }
        if let Some(w) = next {
            b.play_checkered(Move::from_word(w))
                .expect("valid owned game");
        }
    }
    Ok(out)
}
fn digest_ids(ids: &[chessdb_core_poc::GameId]) -> String {
    let mut h = Sha256::new();
    for id in ids {
        h.update(id.0.to_le_bytes());
    }
    format!("{:x}", h.finalize())
}
fn main() -> Any<()> {
    let path = std::env::args().nth(1).expect("database path");
    let lab = UnifiedLab::open_readonly(
        Path::new(&path),
        Path::new(&path).parent().unwrap(),
        16 * 1024 * 1024 * 1024usize,
    )?;
    let c = Cancel::default();
    let ann =
        |scope, criterion| q::Expr::atom(q::RecordAtom::Annotation(Predicate { scope, criterion }));
    let any = ann(Scope::Any, Criterion::Any);
    let text = ann(Scope::Any, Criterion::Kind(Kind::Text));
    let symbol = ann(Scope::Any, Criterion::Symbol(1));
    let initial = ann(Scope::Initial, Criterion::Kind(Kind::Text));
    let variation = ann(Scope::VariationMove, Criterion::Kind(Kind::Text));
    let contains = ann(
        Scope::Any,
        Criterion::Text {
            value: "the".into(),
            mode: TextMatch::Contains,
        },
    );
    let year = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Number {
        field: q::NumberField::Year,
        min: Some(2020),
        max: None,
    }));
    let mut board = Board::startpos();
    gigachess::san::play_san(&mut board, &["e4"]).unwrap();
    let target = q::ExactPosition::from_board(&board);
    let position = |atom| {
        q::Expr::atom(q::RecordAtom::Exists(
            q::PositionSearch::new(
                q::Expr::atom(atom),
                q::Window::new(
                    1,
                    40,
                    1,
                    MoveNumbering::Relative,
                    q::VariationScope::Mainline,
                )
                .unwrap(),
            )
            .unwrap(),
        ))
    };
    let exact = position(q::BoardAtom::Exact(target.clone()));
    let mut material = MaterialCondition::default();
    material.white.rooks = Some(Count::exactly(1));
    let mat = position(q::BoardAtom::Material(material));
    let cases = [
        ("any", any.clone()),
        ("not_any", any.negate()),
        ("text", text.clone()),
        ("symbol_1", symbol.clone()),
        ("initial", initial),
        ("variation", variation),
        ("contains_the", contains),
        ("text_and_symbol", text.clone().and(symbol.clone())),
        ("year_and_text", year.and(text.clone())),
        ("symbol_and_e4", symbol.clone().and(exact)),
        ("text_and_material", text.and(mat)),
    ];
    let queries: Vec<_> = cases
        .iter()
        .map(|(_, e)| q::Query::new(e.clone()).with_eligibility(q::Eligibility::GamesAndAnalysis))
        .collect();
    let (snapshot, high, count, table_bytes) = lab.read_with_cancel(&c, |s, _| {
        Ok((
            s.id(),
            s.high_water()?,
            s.count()?,
            s.physical_table_bytes()?,
        ))
    })?;
    assert_eq!(high, count, "fresh compacted fixture must have dense IDs");
    let mut expected = vec![vec![]; cases.len()];
    let mut h = Sha256::new();
    let mut records = 0u64;
    let mut item_count = 0u64;
    let mut witness_count = 0u64;
    for first in (1..=high).step_by(512) {
        lab.read_with_cancel(&c, |s, c| {
            assert_eq!(s.id(), snapshot);
            for raw in first..=(first + 511).min(high) {
                let r = s.playable_record(GameId(raw), c)?;
                if !RecordScope::GamesAndAnalysis.accepts(r.attributes.kind) {
                    continue;
                }
                let g = &r.game;
                let id = g.header.id;
                let mut items = Vec::new();
                owned(&g.line, &mut vec![], 0, &mut items);
                let mut actual = Vec::new();
                assert!(s.visit_shared_annotations(
                    id,
                    Demand::ALL,
                    |a| {
                        assert!(a.provenance.is_none());
                        let (path, ply, tag) = match a.attachment {
                            Attachment::Initial { path } => (path, None, 0),
                            Attachment::Move {
                                path,
                                ply,
                                placement,
                            } => (
                                path,
                                Some(ply),
                                match placement {
                                    Placement::Before => 1,
                                    Placement::After => 2,
                                    Placement::Unspecified => 3,
                                    _ => panic!("placement"),
                                },
                            ),
                            _ => panic!("unexpected stored attachment"),
                        };
                        let (t, v) = match a.value {
                            AnnValue::Text(t) => (t.to_owned(), 0),
                            AnnValue::Symbol(v) => (String::new(), v),
                            _ => panic!("unexpected stored value"),
                        };
                        actual.push((path.to_vec(), ply, tag, t, v));
                        Ok(())
                    },
                    c
                )?);
                assert_eq!(items, actual, "record {}", id.0);
                records += 1;
                item_count += items.len() as u64;
                h.update(id.0.to_le_bytes());
                h.update(serde_json::to_vec(&items).unwrap());
                let any = !items.is_empty();
                let text = items.iter().any(|x| x.2 != 3);
                let symbol = items.iter().any(|x| x.4 == 1);
                let initial = items.iter().any(|x| x.2 == 0);
                let variation = items
                    .iter()
                    .any(|x| !x.0.is_empty() && matches!(x.2, 1 | 2));
                let contains = items.iter().any(|x| {
                    let mut s = String::new();
                    fold_into(&x.3, &mut s);
                    s.contains("the")
                });
                let year = g.header.date.year.is_some_and(|v| v >= 2020);
                let w1 = if symbol {
                    witnesses(g, &target, false)?
                } else {
                    vec![]
                };
                let w2 = if text {
                    witnesses(g, &target, true)?
                } else {
                    vec![]
                };
                for (index, w) in [(9, &w1), (10, &w2)] {
                    if (index == 9 && symbol) || (index == 10 && text) {
                        let query = queries[index]
                            .clone()
                            .with_projection(q::Projection::AllWitnesses);
                        let got = s.shared_record_witnesses(GameId(id.0), &query, c)?;
                        assert_eq!(
                            got.as_deref(),
                            if w.is_empty() {
                                None
                            } else {
                                Some(w.as_slice())
                            },
                            "witness {} case {}",
                            id.0,
                            index
                        );
                        witness_count += w.len() as u64;
                    }
                }
                for (i, yes) in [
                    any,
                    !any,
                    text,
                    symbol,
                    initial,
                    variation,
                    contains,
                    text && symbol,
                    year && text,
                    !w1.is_empty(),
                    !w2.is_empty(),
                ]
                .into_iter()
                .enumerate()
                {
                    if yes {
                        expected[i].push(chessdb_core_poc::GameId(id.0));
                    }
                }
            }
            Ok(())
        })?;
    }
    let inventory = json!({"records":records,"items":item_count,"witnesses":witness_count,"sha256":format!("{:x}",h.finalize())});
    let mut reports = Vec::new();
    for (i, (name, _)) in cases.iter().enumerate() {
        let query = &queries[i];
        let ids = &expected[i];
        let mut samples = [vec![], vec![]];
        let mut profiles = [Value::Null, Value::Null];
        for round in 0..6 {
            for arm in [round % 2, 1 - round % 2] {
                let start = Instant::now();
                let (p, a) = lab.read_with_cancel(&c, |s, c| {
                    assert_eq!(s.id(), snapshot);
                    s.shared_query_page_annotation_profile(
                        query,
                        &q::PageRequest::new(1000).unwrap().with_total(),
                        c,
                        true,
                        arm == 1,
                    )
                })?;
                let ns = start.elapsed().as_nanos() as u64;
                assert_eq!(p.page.exact_total, Some(ids.len() as u64));
                assert_eq!(p.page.ids, ids[..ids.len().min(1000)]);
                if round > 0 {
                    samples[arm].push(ns);
                }
                let d = p.diagnostics;
                profiles[arm] = json!({"eligible":d.eligible_headers,"header_rejected":d.header_rejected,"replayed_records":d.replayed_records,"summary_decided":d.summary_decided,"column_lookups":a.column_lookups,"payload_bytes":a.payload_bytes,"items":a.items,"variation_descriptors":a.variation_descriptors,"cache_hits":a.cache_hits,"replay_avoided":a.replay_avoided,"replayed_positions":a.replayed_positions});
            }
        }
        for arm in [false, true] {
            let mut req = q::PageRequest::new(1000)?;
            let mut got = Vec::new();
            loop {
                let (p, _) = lab.read_with_cancel(&c, |s, c| {
                    assert_eq!(s.id(), snapshot);
                    s.shared_query_page_annotation_profile(query, &req, c, true, arm)
                })?;
                got.extend(p.page.ids);
                if let Some(next) = p.page.next {
                    req = q::PageRequest::new(1000)?.after(next);
                } else {
                    break;
                }
            }
            assert_eq!(&got, ids, "complete membership {name}");
        }
        reports.push(json!({"case":name,"count":ids.len(),"membership_sha256":digest_ids(ids),"control_ns":samples[0],"candidate_ns":samples[1],"control":profiles[0],"candidate":profiles[1]}));
    }
    lab.close();
    println!(
        "{}",
        json!({"complete":true,"inventory":inventory,"comparisons":reports,"table_bytes":table_bytes,"new_persistent_bytes":0})
    );
    Ok(())
}
