//! Test-only adapter from pinned CBVault oracle case descriptions.
//! No production query grammar or binding is defined by this example.
use plybyte_core::*;
use plybyte_index_lab::material_experiment::*;
use plybyte_native::{
    unified_api::UnifiedLab, IndexOptions, Mutation, NativeDatabase, NativeOptions,
};
use serde_json::json;
use std::{io::BufReader, path::Path, time::Duration};
type Any<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn side_counts(text: &str, s: &mut SideMaterial) -> Any<()> {
    for token in text.split_whitespace() {
        let (role, v) = token.split_at(1);
        let count = if let Some((a, b)) = v.split_once("..") {
            Count {
                min: if a.is_empty() { i8::MIN } else { a.parse()? },
                max: if b.is_empty() { i8::MAX } else { b.parse()? },
            }
        } else {
            Count::exactly(v.parse()?)
        };
        *match role {
            "Q" => &mut s.queens,
            "R" => &mut s.rooks,
            "B" => &mut s.bishops,
            "N" => &mut s.knights,
            "P" => &mut s.pawns,
            "M" => &mut s.minors,
            "T" => &mut s.total,
            _ => return Err("fixture role".into()),
        } = Some(count);
    }
    Ok(())
}
fn side_flags(text: &str, s: &mut SideMaterial) -> Any<()> {
    for token in text.split(',') {
        let (name, want) = token
            .strip_prefix('!')
            .map_or((token, true), |s| (s, false));
        *match name {
            "doubled" => &mut s.pawn_flags.doubled,
            "passed" => &mut s.pawn_flags.passed,
            "connected" => &mut s.pawn_flags.connected,
            "isolated" => &mut s.pawn_flags.isolated,
            "backward" => &mut s.pawn_flags.backward,
            _ => return Err("fixture pawn flag".into()),
        } = Some(want);
    }
    Ok(())
}
fn parse(args: &[String]) -> Any<MaterialQuery> {
    let mut q = MaterialQuery::default();
    assert!(args.len().is_multiple_of(2));
    for pair in args.chunks_exact(2) {
        let v = pair[1].as_str();
        match pair[0].as_str() {
            "--white-material" => side_counts(v, &mut q.white)?,
            "--black-material" => side_counts(v, &mut q.black)?,
            "--white-pawns" => side_flags(v, &mut q.white)?,
            "--black-pawns" => side_flags(v, &mut q.black)?,
            "--material-last" => q.last = v.parse()?,
            "--material-length" => q.length = v.parse()?,
            "--move-numbering" => {
                assert_eq!(v, "relative");
                q.numbering = plybyte_index_lab::advanced::MoveNumbering::Relative;
            }
            "--material-flags" => {
                for f in v.split(',') {
                    *match f {
                        "ignore-colours" => &mut q.ignore_colours,
                        "difference" => &mut q.difference,
                        "total" => &mut q.total,
                        "opposite-bishops" => &mut q.opposite_bishops,
                        "even-bishops" => &mut q.even_bishops,
                        "good-bishop" => &mut q.good_bishop,
                        "bad-bishop" => &mut q.bad_bishop,
                        "symmetric" => &mut q.symmetric,
                        "not-symmetric" => &mut q.not_symmetric,
                        "one-wing" => &mut q.one_wing,
                        "both-wings" => &mut q.both_wings,
                        _ => return Err("fixture material flag".into()),
                    } = true;
                }
            }
            _ => return Err("fixture argument".into()),
        }
    }
    Ok(q)
}
fn main() -> Any<()> {
    let a: Vec<_> = std::env::args().collect();
    assert_eq!(a.len(), 4);
    let cases: std::collections::BTreeMap<String, Vec<String>> =
        serde_json::from_reader(std::fs::File::open(&a[2])?)?;
    let opts = NativeOptions {
        map_bytes: 64 * 1024 * 1024,
        max_read_age: Duration::from_secs(30),
    };
    let c = Cancel::default();
    let path = Path::new(&a[3]);
    let db = NativeDatabase::create(path, IndexOptions::PERSONAL, opts)?;
    let imported = db
        .import_pgn(BufReader::new(std::fs::File::open(&a[1])?), 4, &c)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(imported.committed, 14);
    let mut r = db.read(&c, |s| s.record(GameId(2)))?;
    r.attributes.kind = records::RecordKind::Analysis;
    db.commit(
        db.snapshot_id()?,
        vec![Mutation::ReplaceRecord(r), Mutation::Delete(GameId(3))],
        &c,
    )?;
    db.close();
    let lab = UnifiedLab::open_configured(path, None, true, opts.map_bytes, opts.max_read_age)?;
    let mut rows = vec![];
    for (name, args) in cases {
        let q = CompiledMaterial::new(parse(&args)?)?;
        for scope in [
            records::RecordScope::Games,
            records::RecordScope::Analysis,
            records::RecordScope::GamesAndAnalysis,
        ] {
            for occ in [Occurrences::FirstPerGame, Occurrences::All] {
                let mut expected = None;
                for plan in [
                    Plan::UncachedReplay,
                    Plan::UncachedSummary,
                    Plan::Replay,
                    Plan::Summary,
                    Plan::Early,
                    Plan::Auto,
                ] {
                    let mut hits = vec![];
                    let d = lab.read_with_cancel(&c, |s, c| {
                        s.material_visit_experimental(
                            &q,
                            &Filter::All,
                            scope,
                            occ,
                            plan,
                            false,
                            c,
                            |id, hs| {
                                for h in hs {
                                    assert!(h.variation.is_empty());
                                    hits.push(json!([id.0, h.ply, h.next]));
                                }
                                Ok(())
                            },
                        )
                    })?;
                    let sig = json!({"matches":d.matches,"hits":hits});
                    if let Some(e) = &expected {
                        assert_eq!(e, &sig, "{name} {scope:?} {occ:?} {plan:?}");
                    } else {
                        expected = Some(sig);
                    }
                }
                rows.push(json!({"case":name,"scope":format!("{scope:?}"),"occurrences":format!("{occ:?}"),"identity":expected.unwrap()}));
            }
        }
    }
    verify_combined(&lab, &c)?;
    lab.close();
    println!(
        "{}",
        json!({"rows":rows,"imported":imported.committed,"analysis":[2],"deleted":[3]})
    );
    Ok(())
}

/// Compare the fused native scanner with independent owned replay controls.
/// This runs in the fixture gate; it does not change the external oracle JSON.
fn verify_combined(lab: &UnifiedLab, c: &Cancel) -> Any<()> {
    use plybyte_index_lab::advanced::{
        parse_fragment,
        records::{classify_ending, Ending},
        CompiledFragment, FragmentQuery, Work,
    };
    let games = lab.read_with_cancel(c, |s, c| s.games(c))?;
    for pawns in [1, 7, 8] {
        let m = CompiledMaterial::new(MaterialQuery {
            white: SideMaterial {
                pawns: Some(Count::exactly(pawns)),
                ..Default::default()
            },
            ..Default::default()
        })?;
        for text in ["Pe4", "Pd4", "Ka1", "Ke1"] {
            for scope in [Scope::Mainline, Scope::AllVariations] {
                let f = FragmentQuery {
                    look_for: parse_fragment(text)?,
                    scope,
                    length: 2,
                    ..Default::default()
                };
                let p = CompiledFragment::new(f.clone())?;
                for ending in [None, Some(Ending::Other), Some(Ending::Mate)] {
                    let mut expected = vec![];
                    for g in &games {
                        if let Some(want) = ending {
                            if classify_ending(g, c)? != want {
                                continue;
                            }
                        }
                        let words: Vec<_> = g
                            .line
                            .moves
                            .iter()
                            .flat_map(|n| n.word.to_le_bytes())
                            .collect();
                        let mut mh = vec![];
                        let mut ph = vec![];
                        m.visit_mainline_uncached(
                            (g.header.id, &g.start, &words),
                            Occurrences::All,
                            c,
                            &mut Work::default(),
                            |h| {
                                mh.push(h);
                                Ok(())
                            },
                        )?;
                        p.visit_hits(g, Occurrences::All, c, &mut Work::default(), |h| {
                            ph.push(h);
                            Ok(())
                        })?;
                        if !mh.is_empty() && !ph.is_empty() {
                            expected.push((g.header.id, mh, ph));
                        }
                    }
                    for plan in [Plan::Replay, Plan::Summary, Plan::Auto] {
                        let mut got = vec![];
                        lab.read_with_cancel(c, |s, c| {
                            s.combined_material_visit_experimental(
                                &m,
                                &f,
                                ending,
                                &Filter::All,
                                records::RecordScope::GamesAndAnalysis,
                                plan,
                                1,
                                false,
                                c,
                                |id, h| {
                                    got.push((id, h.material, h.position));
                                    Ok(())
                                },
                            )
                        })?;
                        assert_eq!(
                            got, expected,
                            "combined {text} {pawns} {scope:?} {ending:?} {plan:?}"
                        );
                    }
                }
            }
        }
    }
    Ok(())
}
