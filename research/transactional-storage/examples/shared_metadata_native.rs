//! Actual common nominal query, native CBVault and official LMDB, source
//! mapping and independent expected identities. Generated fixture only.
use cbvault::{
    bridge::Database,
    query::{
        self, EloMode, EloQuery, MetadataQuery, OccurrenceOptions, PlayerName, PositionQuery,
        RecordScope, TextMatch,
    },
};
use cbvault_fixtures::{twocbh, TempDb};
use chessdb_core_poc::{metadata::Range, BorrowedRecords, GameId as SharedId};
use gigachess::Board;
use plybyte_core::{records::RecordScope as LocalScope, Cancel, GameId, Occurrences};
use plybyte_index_lab::Source;
use plybyte_transactional_experiments::unified_api::{Mutation, UnifiedLab};
use std::{collections::BTreeMap, path::Path};
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn main() -> R<()> {
    let tmp = TempDb::create("shared_metadata_native");
    let mut b = twocbh::Builder::new();
    b.player("Morphy", "Paul");
    b.player("Anderssen", "Adolf");
    b.tournament_with_type("Paris", "FRA", 0, 0);
    let m = b.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4 e7e5"));
    let r = b.game(m);
    twocbh::set_entities(r, 0, 1, 0);
    r[0x30..0x40].fill(0xff);
    r[0x60..0x62].copy_from_slice(&2600u16.to_le_bytes());
    r[0x70..0x72].copy_from_slice(&2500u16.to_le_bytes());
    let m = b.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4 e7e5"));
    let r = b.game(m);
    r[2] = 2;
    r[0x30..0x40].fill(0xff);
    let m = b.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4 e7e5"));
    let r = b.game(m);
    r[0] |= 0x80;
    r[0x30..0x40].fill(0xff);
    let m = b.moves(1, &twocbh::words(&mut Board::startpos(), ""));
    let r = b.game(m);
    r[2] = 3;
    r[0x30..0x40].fill(0xff);
    b.write_to(&tmp);
    let source = tmp.base();
    let cb = Database::open(&source)?;
    let scratch = std::env::args_os().nth(1).ok_or("scratch directory")?;
    let scratch = Path::new(&scratch);
    let db = UnifiedLab::open(&scratch.join("portable-meta.db"), scratch, Some([81; 16]))?;
    let c = Cancel::default();
    let mut records = vec![];
    plybyte::cbvault_bridge::stream_playable_records(
        &source,
        LocalScope::GamesAndAnalysis,
        &c,
        |r| {
            records.push(r);
            Ok(())
        },
    )?;
    let native: Vec<_> = records
        .iter()
        .map(|r| r.attributes.provenance.as_ref().and_then(|p| p.source_record()).unwrap().0)
        .collect();
    assert_eq!(native, [1, 2]);
    // Deliberately reverse the insertion order, ensuring native IDs cannot
    // accidentally be compared across different source databases.
    let mut records: Vec<_> = records.into_iter().rev().collect();
    let ids: Vec<_> = records
        .iter()
        .map(|r| r.attributes.provenance.as_ref().and_then(|p| p.source_record()).unwrap().0)
        .collect();
    let (_, local, _) = db.apply_measured(
        db.read(|p, _| Ok(p.id()))?,
        records.drain(..).map(Mutation::InsertRecord).collect(),
        &c,
    )?;
    let mapping: BTreeMap<GameId, u64> = local.into_iter().zip(ids).collect();
    assert_eq!(mapping[&GameId(1)], 2);
    let base = MetadataQuery::default();
    let fragment = PositionQuery {
        look_for: query::parse_fragment("Pe4")?,
        ..Default::default()
    };
    let strict = PositionQuery {
        look_for: query::parse_fragment("Pe4 pe5 Nf3")?,
        last: 1,
        ..Default::default()
    };
    let cases = [
        ("default", base.clone(), vec![1]),
        (
            "all",
            MetadataQuery {
                record_scope: RecordScope::GamesAndAnalysis,
                ..base.clone()
            },
            vec![1, 2],
        ),
        (
            "analysis",
            MetadataQuery {
                record_scope: RecordScope::Analysis,
                ..base.clone()
            },
            vec![2],
        ),
        (
            "player",
            MetadataQuery {
                white: PlayerName::parse("Morphy, Paul"),
                ..base.clone()
            },
            vec![1],
        ),
        (
            "swapped",
            MetadataQuery {
                white: PlayerName::parse("Anderssen"),
                black: PlayerName::parse("Morphy"),
                ignore_colours: true,
                ..base.clone()
            },
            vec![1],
        ),
        (
            "exact-negative",
            MetadataQuery {
                white: PlayerName::parse("Morph"),
                names_match: TextMatch::Exact,
                ..base.clone()
            },
            vec![],
        ),
        (
            "event",
            MetadataQuery {
                tournament: Some("Paris".into()),
                ..base.clone()
            },
            vec![1],
        ),
        (
            "site",
            MetadataQuery {
                tournament: Some("FRA".into()),
                ..base.clone()
            },
            vec![1],
        ),
        (
            "rating",
            MetadataQuery {
                elo: Some(EloQuery {
                    range: Range::new(2550, 2550),
                    mode: EloMode::Average,
                }),
                ..base.clone()
            },
            vec![1],
        ),
        (
            "unknown-rating",
            MetadataQuery {
                record_scope: RecordScope::Analysis,
                elo: Some(EloQuery {
                    range: Range::at_least(1),
                    mode: EloMode::One,
                }),
                ..base.clone()
            },
            vec![],
        ),
        (
            "combined",
            MetadataQuery {
                white: PlayerName::parse("Morphy"),
                position: Some(fragment.clone()),
                ..base.clone()
            },
            vec![1],
        ),
        (
            "combined-analysis",
            MetadataQuery {
                record_scope: RecordScope::Analysis,
                position: Some(fragment),
                ..base.clone()
            },
            vec![2],
        ),
        (
            "strict-negative",
            MetadataQuery {
                position: Some(strict),
                ..base
            },
            vec![],
        ),
    ];
    for (label, q, expected) in cases {
        // Compiler proves identical nominal type, no adapter/wrapper.
        let common: &plybyte::metadata::MetadataQuery = &q;
        let found = query::search(&cb, &q, 1)?;
        assert!(found.complete && found.failed == 0);
        assert_eq!(
            found.ids.iter().map(|&x| u64::from(x)).collect::<Vec<_>>(),
            expected,
            "CBVault {label}"
        );
        let mut cb_hits = vec![];
        if let Some(f) = &q.position {
            for id in &found.ids {
                query::visit_position_occurrences(
                    &cb,
                    SharedId::from(*id),
                    f,
                    OccurrenceOptions {
                        scope: q.record_scope,
                        ..Default::default()
                    },
                    |h| cb_hits.push((h.game.0, h.variation.to_vec(), h.ply, h.next)),
                )?;
            }
        }
        let mut native_ids = vec![];
        let mut hits = vec![];
        db.read(|p, c| {
            let d = p.visit_shared_query(common, Occurrences::All, c, |id, h| {
                native_ids.push(mapping[&id]);
                for h in h {
                    hits.push((mapping[&h.game], h.variation, h.ply, h.next));
                }
                Ok(())
            })?;
            assert_eq!(d.matches, native_ids.len() as u64);
            Ok(())
        })?;
        native_ids.sort_unstable();
        hits.sort_unstable();
        cb_hits.sort_unstable();
        assert_eq!(native_ids, expected, "PlyByte {label}");
        assert_eq!(hits, cb_hits, "occurrence identity {label}");
        if label.starts_with("combined") {
            assert_eq!(hits.iter().map(|x| x.2).collect::<Vec<_>>(), vec![1, 2]);
            assert!(hits[0].3.is_some());
            assert!(hits[1].3.is_none());
        }
        println!("{label}: {expected:?}, {} occurrences", hits.len());
    }
    // Borrowed mainline views from each native record; no owned game conversion.
    for (id, native) in &mapping {
        let mut scratch_cb = cbvault::bridge::GameBuf::default();
        let cb_record = BorrowedRecords::record(&cb, SharedId(*native), &mut scratch_cb)?;
        db.read(|p, _| {
            let mut scratch = ();
            let p_record = BorrowedRecords::record(p, SharedId(id.0), &mut scratch)?;
            assert_eq!(p_record.mainline().collect::<Vec<_>>(), cb_record.moves);
            assert_eq!(p_record.header.id, *id);
            assert_eq!(p.id().source, [81; 16]);
            Ok(())
        })?;
    }
    db.close();
    println!("all shared metadata and borrowed occurrence cases passed");
    Ok(())
}
