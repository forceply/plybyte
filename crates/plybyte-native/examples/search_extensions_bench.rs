//! Native same-file annotation qualification and bounded temporal kernel
//! comparison. No public annotation or manoeuvre grammar.
use chessdb_core_poc::query::Fact;
use plybyte_core::*;
use plybyte_index_lab::Source;
use plybyte_native::{search_extensions::*, unified_api::UnifiedLab};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    hint::black_box,
    path::Path,
    time::{Duration, Instant},
};
type Any<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Default)]
struct Identity {
    hash: Sha256,
    records: u64,
    text_records: u64,
    symbol_records: u64,
    variation_records: u64,
    items: u64,
    text_bytes: u64,
}
impl Identity {
    fn item(&mut self, path: &[u32], ply: Option<u32>, item: AnnotationItem<'_>) {
        self.items += 1;
        self.hash.update((path.len() as u32).to_le_bytes());
        for i in path {
            self.hash.update(i.to_le_bytes());
        }
        self.hash.update(ply.unwrap_or(u32::MAX).to_le_bytes());
        let (tag, s) = match item {
            AnnotationItem::InitialText(s) => (0, s),
            AnnotationItem::Before(s) => (1, s),
            AnnotationItem::After(s) => (2, s),
            AnnotationItem::Symbol(n) => {
                self.hash.update([3]);
                self.hash.update(n.to_le_bytes());
                return;
            }
        };
        self.hash.update([tag]);
        self.hash.update((s.len() as u64).to_le_bytes());
        self.hash.update(s.as_bytes());
        self.text_bytes += s.len() as u64;
    }
    fn record(&mut self, id: GameId) {
        self.records += 1;
        self.hash.update(id.0.to_le_bytes());
    }
    fn presence(&mut self, p: AnnotationPresence) {
        self.text_records += u64::from(p.text);
        self.symbol_records += u64::from(p.symbols);
        self.variation_records += u64::from(p.variations);
        self.hash.update([
            u8::from(p.text),
            u8::from(p.symbols),
            u8::from(p.variations),
        ]);
    }
    fn finish(self) -> Value {
        json!({"records":self.records,"text_records":self.text_records,"symbol_records":self.symbol_records,"variation_records":self.variation_records,"items":self.items,"text_bytes":self.text_bytes,"sha256":format!("{:x}",self.hash.finalize())})
    }
}
fn owned(line: &Line, path: &mut Vec<u32>, p: &mut AnnotationPresence, identity: &mut Identity) {
    for s in &line.initial_comments {
        p.text = true;
        identity.item(path, None, AnnotationItem::InitialText(s));
    }
    for (i, n) in line.moves.iter().enumerate() {
        for s in &n.annotation.before {
            p.text = true;
            identity.item(path, Some(i as u32), AnnotationItem::Before(s));
        }
        for s in &n.annotation.after {
            p.text = true;
            identity.item(path, Some(i as u32), AnnotationItem::After(s));
        }
        for &v in &n.annotation.nags {
            p.symbols = true;
            identity.item(path, Some(i as u32), AnnotationItem::Symbol(v));
        }
    }
    for (i, n) in line.moves.iter().enumerate() {
        for (j, l) in n.alternatives.iter().enumerate() {
            p.variations = true;
            path.extend([i as u32, j as u32]);
            owned(l, path, p, identity);
            path.truncate(path.len() - 2);
        }
    }
}
fn annotation_bench(lab: &UnifiedLab, c: &Cancel) -> Any<Value> {
    let mut rows = vec![];
    for stride in [1, 32] {
        let mut baseline = None;
        let mut samples = [vec![], vec![]];
        for round in 0..6 {
            for arm in [round % 2, 1 - round % 2] {
                let start = Instant::now();
                let id = lab.read_with_cancel(c, |s, c| {
                    let mut id = Identity::default();
                    s.visit_eligible_ids_experimental(
                        records::RecordScope::GamesAndAnalysis,
                        c,
                        |game| {
                            if game.0 % stride != 0 {
                                return Ok(());
                            }
                            id.record(game);
                            let p = if arm == 0 {
                                let g = s.game(game, c)?;
                                let mut p = AnnotationPresence::default();
                                owned(&g.line, &mut vec![], &mut p, &mut id);
                                p
                            } else {
                                let f =
                                    s.visit_stored_annotations(game, c, |path, ply, item| {
                                        id.item(path, ply, item);
                                        Ok(())
                                    })?;
                                let Fact::Value(p) = f.stored else {
                                    return Err(Error::Corrupt("stored facts".into()));
                                };
                                p
                            };
                            id.presence(p);
                            Ok(())
                        },
                    )?;
                    Ok(id.finish())
                })?;
                let ns = start.elapsed().as_nanos() as u64;
                if let Some(e) = &baseline {
                    assert_eq!(&id, e);
                } else {
                    baseline = Some(id);
                }
                if round > 0 {
                    samples[arm].push(ns);
                }
            }
        }
        rows.push(json!({"stride":stride,"identity":baseline,"owned_ns":samples[0],"borrowed_ns":samples[1]}));
    }
    // Existing sparse table keys are already a zero-new-storage coarse
    // presence index. Measure the scan separately from decoded masks.
    let t = Instant::now();
    let possible = lab.read_with_cancel(c, |s, c| {
        let (mut records, mut ann, mut variation) = (0u64, 0u64, 0u64);
        s.visit_eligible_ids_experimental(records::RecordScope::GamesAndAnalysis, c, |id| {
            let (a, v) = s.annotation_columns_experimental(id, c)?;
            records += 1;
            ann += u64::from(a);
            variation += u64::from(v);
            Ok(())
        })?;
        Ok(json!({"records":records,"annotation_rows":ann,"variation_rows":variation}))
    })?;
    let n = possible["records"].as_u64().unwrap();
    let full = &rows[0]["identity"];
    assert_eq!(n, full["records"].as_u64().unwrap());
    assert!(
        possible["annotation_rows"].as_u64().unwrap() >= full["text_records"].as_u64().unwrap()
    );
    assert!(
        possible["annotation_rows"].as_u64().unwrap() >= full["symbol_records"].as_u64().unwrap()
    );
    assert_eq!(possible["variation_rows"], full["variation_records"]);
    Ok(
        json!({"comparisons":rows,"column_presence":possible,"column_scan_ns":t.elapsed().as_nanos() as u64,"hypothetical_dense_mask_bytes":n,"new_persistent_bytes":0}),
    )
}
fn subset_dp(masks: &[u16], steps: u8) -> bool {
    let n = 1usize << steps;
    let mut seen = vec![false; n];
    seen[0] = true;
    let required = n - 1;
    for &m in masks {
        for state in (0..n).rev() {
            if !seen[state] {
                continue;
            }
            let mut remaining = usize::from(m) & required & !state;
            while remaining != 0 {
                let bit = remaining & remaining.wrapping_neg();
                seen[state | bit] = true;
                remaining &= remaining - 1;
            }
        }
        if seen[required] {
            return true;
        }
    }
    false
}
fn temporal_bench(c: &Cancel) -> Any<Value> {
    let mut rows = vec![];
    for steps in [4, 8, 12, 16] {
        let n = usize::from(steps);
        let all = if steps == 16 {
            u16::MAX
        } else {
            (1u16 << steps) - 1
        };
        for (case, masks) in [
            (
                "disjoint",
                (0..n * 2).map(|i| 1u16 << (i % n)).collect::<Vec<_>>(),
            ),
            ("dense", vec![all; n * 2]),
            // All step bits reachable but n-1 matching plies: Hall failure.
            (
                "distinct_failure",
                (0..n * 2)
                    .map(|i| if i < n - 1 { all } else { 0 })
                    .collect(),
            ),
            (
                "overlap",
                (0..n * 2)
                    .map(|i| (1u16 << (i % n)) | (1u16 << ((i + 1) % n)))
                    .collect(),
            ),
        ] {
            let expected = subset_dp(&masks, steps);
            let w = distinct_witnesses(&masks, steps, c)?;
            assert_eq!(w.is_some(), expected);
            if let Some(w) = w {
                assert_eq!(w.iter().collect::<std::collections::BTreeSet<_>>().len(), n);
                for (j, i) in w.into_iter().enumerate() {
                    assert_ne!(masks[i] & (1 << j), 0);
                }
            }
            let (mut dp_ns, mut match_ns) = (vec![], vec![]);
            for round in 0..6 {
                for arm in [round % 2, 1 - round % 2] {
                    let t = Instant::now();
                    let result = if arm == 0 {
                        subset_dp(black_box(&masks), steps)
                    } else {
                        distinct_witnesses(black_box(&masks), steps, c)?.is_some()
                    };
                    assert_eq!(result, expected);
                    let ns = t.elapsed().as_nanos() as u64;
                    if round > 0 {
                        if arm == 0 {
                            dp_ns.push(ns);
                        } else {
                            match_ns.push(ns);
                        }
                    }
                }
            }
            rows.push(json!({"steps":steps,"plies":masks.len(),"case":case,"exists":expected,"subset_dp_ns":dp_ns,"matching_ns":match_ns,"dp_state_bytes":1usize<<steps,"matching_max_slots":256}));
        }
    }
    Ok(json!(rows))
}
fn main() -> Any<()> {
    let args: Vec<_> = std::env::args().collect();
    let c = Cancel::default();
    if args.len() == 1 {
        println!("{}", json!({"temporal":temporal_bench(&c)?}));
        return Ok(());
    }
    assert_eq!(args.len(), 2);
    let db = UnifiedLab::open_configured(
        Path::new(&args[1]),
        None,
        true,
        32usize * 1024 * 1024 * 1024,
        Duration::from_secs(1800),
    )?;
    let report = json!({"complete":true,"annotations":annotation_bench(&db,&c)?,"temporal":temporal_bench(&c)?});
    db.close();
    println!("{}", report);
    Ok(())
}
