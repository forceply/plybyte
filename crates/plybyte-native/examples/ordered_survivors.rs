//! Same automatic fragment pipeline, scalar vs bounded ordered survivors.
use plybyte_core::*;
use plybyte_index_lab::advanced::{records::CompiledMetadata, *};
use plybyte_native::{unified_api::UnifiedLab, NativeOptions};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    hint::black_box,
    path::Path,
    time::{Duration, Instant},
};
type Any<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn cases() -> Vec<(&'static str, FragmentQuery, Filter)> {
    [
        ("p6-bb5", "Bb5", 40, Scope::Mainline),
        ("initial", "Pe2", 1, Scope::Mainline),
        ("short-window", "Pe4", 2, Scope::Mainline),
        ("rare-bishop", "Ba8", 40, Scope::Mainline),
        ("broad", "Xe4", 40, Scope::Mainline),
        ("variation-fallback", "Pd4", 40, Scope::AllVariations),
        ("metadata-fallback", "Pe2", 2, Scope::Mainline),
    ]
    .into_iter()
    .map(|(name, look, last, scope)| {
        let filter = if name == "metadata-fallback" {
            Filter::Text {
                field: Field::White,
                mode: TextMatch::Exact,
                value: "Alpha".into(),
            }
        } else {
            Filter::All
        };
        (
            name,
            FragmentQuery {
                look_for: parse_fragment(look).unwrap(),
                last,
                scope,
                ..Default::default()
            },
            filter,
        )
    })
    .collect()
}

fn identity(
    lab: &UnifiedLab,
    c: &Cancel,
    f: &CompiledFragment,
    filter: &Filter,
    m: &CompiledMetadata,
    occ: Occurrences,
    batch: usize,
) -> Result<Value> {
    lab.read_with_cancel(c,|s,c|{
        let mut hash=Sha256::new();let mut last=0;let mut hits=0u64;
        let d=s.fragment_visit_auto_batched(f,filter,m,occ,c,false,batch,|id,rows|{
            assert!(id.0>last);last=id.0;
            hash.update(id.0.to_le_bytes());hash.update((rows.len() as u64).to_le_bytes());
            for h in rows{
                hits+=1;hash.update(h.ply.to_le_bytes());
                hash.update((h.variation.len() as u64).to_le_bytes());
                for x in h.variation{hash.update(x.to_le_bytes());}
                hash.update(h.next.map_or(65536,u32::from).to_le_bytes());
            }
            Ok(())
        })?;
        Ok(json!({"matches":d.matches,"hits":hits,"sha256":format!("{:x}",hash.finalize()),"bodies":d.bodies,"positions":d.work.positions_tested,"moves":d.work.moves_replayed}))
    })
}
fn main() -> Any<()> {
    let a: Vec<_> = std::env::args().collect();
    assert_eq!(a.len(), 3);
    let opts = NativeOptions {
        map_bytes: 32usize * 1024 * 1024 * 1024,
        max_read_age: Duration::from_secs(1800),
    };
    let lab = UnifiedLab::open_configured(
        Path::new(&a[1]),
        None,
        true,
        opts.map_bytes,
        opts.max_read_age,
    )?;
    let c = Cancel::default();
    let games = lab.read(|s, _| s.count())?;
    let m = CompiledMetadata::new(plybyte_index_lab::advanced::records::Criteria::default())?;
    let mut output = vec![];
    for (name, q, filter) in cases() {
        let f = CompiledFragment::new(q)?;
        for occ in [Occurrences::FirstPerGame, Occurrences::All] {
            let mut rows = vec![];
            let expected = identity(&lab, &c, &f, &filter, &m, occ, 0)?;
            for batch in [0, 128, 512, 1024] {
                assert_eq!(expected, identity(&lab, &c, &f, &filter, &m, occ, batch)?);
                rows.push(json!({"batch":batch,"ns":[]}));
            }
            // Rotate each round to avoid always warming the same arm last.
            let n = if a[2] == "smoke" { 7 } else { 5 };
            for round in 0..n {
                for offset in 0..4 {
                    let i = (round + offset) % 4;
                    let batch = [0, 128, 512, 1024][i];
                    let t = Instant::now();
                    let d = lab.read_with_cancel(&c, |s, c| {
                        s.fragment_visit_auto_batched(
                            &f,
                            &filter,
                            &m,
                            occ,
                            c,
                            false,
                            batch,
                            |id, h| {
                                black_box((id, h));
                                Ok(())
                            },
                        )
                    })?;
                    let elapsed = t.elapsed().as_nanos() as u64;
                    assert_eq!(d.matches, expected["matches"].as_u64().unwrap());
                    rows[i]["ns"].as_array_mut().unwrap().push(json!(elapsed));
                }
            }
            for row in &mut rows {
                let batch = row["batch"].as_u64().unwrap() as usize;
                let d = lab.read_with_cancel(&c, |s, c| {
                    s.fragment_visit_auto_batched(&f, &filter, &m, occ, c, true, batch, |id, h| {
                        black_box((id, h));
                        Ok(())
                    })
                })?;
                row["profile"] = json!({"batches":d.survivor_batches,"max_batch":d.max_survivor_batch,"candidates":d.candidates,"bodies":d.bodies,"header_ns":d.header_ns,"summary_get_ns":d.summary_get_ns,"summary_filter_ns":d.summary_filter_ns,"body_ns":d.body_ns,"replay_ns":d.replay_ns,"result_ns":d.result_ns});
            }
            output.push(
                json!({"id":name,"occurrences":format!("{occ:?}"),"identity":expected,"arms":rows}),
            );
        }
    }
    lab.close();
    println!("{}", json!({"games":games,"complete":true,"rows":output}));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use plybyte_native::{IndexOptions, Mutation, NativeDatabase};
    #[test]
    fn ordered_batches_match_scalar_with_gaps_analysis_and_partial_tail() {
        let root =
            plybyte_index_lab::create_scratch_dir(&std::env::temp_dir(), "ordered-survivors")
                .unwrap();
        struct Clean(std::path::PathBuf);
        impl Drop for Clean {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Clean(root.clone());
        let path = root.join("db");
        let c = Cancel::default();
        let opts = NativeOptions {
            map_bytes: 64 * 1024 * 1024,
            ..Default::default()
        };
        let db = NativeDatabase::create(&path, IndexOptions::PERSONAL, opts).unwrap();
        let pgn="[White \"Alpha\"]\n[Black \"Beta\"]\n[Result \"*\"]\n\n1. e4 (1. d4 d5) e5 2. Nf3 Nc6 3. Bb5 *\n\n";
        db.import_pgn(std::io::Cursor::new(pgn.repeat(4101)), 128, &c)
            .unwrap();
        let mut r = db.read(&c, |s| s.record(GameId(2))).unwrap();
        r.attributes.kind = plybyte_core::records::RecordKind::Analysis;
        db.commit(
            db.snapshot_id().unwrap(),
            vec![
                Mutation::ReplaceRecord(r),
                Mutation::Delete(GameId(3)),
                Mutation::Delete(GameId(129)),
            ],
            &c,
        )
        .unwrap();
        db.close();
        let lab = UnifiedLab::open_configured(&path, None, true, opts.map_bytes, opts.max_read_age)
            .unwrap();
        let m = CompiledMetadata::new(plybyte_index_lab::advanced::records::Criteria::default())
            .unwrap();
        for (name, q, filter) in cases() {
            let f = CompiledFragment::new(q).unwrap();
            for occ in [Occurrences::FirstPerGame, Occurrences::All] {
                let expected = identity(&lab, &c, &f, &filter, &m, occ, 0).unwrap();
                for batch in [128, 512, 1024] {
                    assert_eq!(
                        expected,
                        identity(&lab, &c, &f, &filter, &m, occ, batch).unwrap()
                    );
                    let d = lab
                        .read_with_cancel(&c, |s, c| {
                            s.fragment_visit_auto_batched(
                                &f,
                                &filter,
                                &m,
                                occ,
                                c,
                                false,
                                batch,
                                |_, _| Ok(()),
                            )
                        })
                        .unwrap();
                    assert!(d.max_survivor_batch <= batch as u64);
                    if name == "initial" {
                        assert_eq!(d.matches, 4098);
                        assert!(d.survivor_batches > 1);
                    }
                    if name.ends_with("fallback") {
                        assert_eq!(d.survivor_batches, 0);
                    }
                }
            }
        }
        let f = CompiledFragment::new(FragmentQuery {
            look_for: parse_fragment("Pe2").unwrap(),
            ..Default::default()
        })
        .unwrap();
        let cancelled = Cancel::default();
        let result = lab.read_with_cancel(&cancelled, |s, c| {
            s.fragment_visit_auto_batched(
                &f,
                &Filter::All,
                &m,
                Occurrences::All,
                c,
                false,
                128,
                |_, _| {
                    cancelled.cancel();
                    Ok(())
                },
            )
        });
        assert!(matches!(result, Err(Error::Cancelled)));
        lab.close();
    }
}
