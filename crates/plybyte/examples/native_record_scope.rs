use plybyte::{
    cbvault_bridge::{record_kind, stream_playable_records},
    records::{Eligibility, RecordKind},
    Cancel, Fact,
};
use std::path::Path;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a = std::env::args().nth(1).ok_or("fixture path")?;
    let db = cbvault::bridge::Database::open(&a)?;
    let c = Cancel::default();
    let out_path = std::env::args().nth(2);
    let mut records = vec![];
    let kinds = (1..=db.records())
        .map(|id| db.header_ref(id).map(|h| record_kind(&h)))
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(
        kinds,
        vec![
            RecordKind::Game,
            RecordKind::Analysis,
            RecordKind::Game,
            RecordKind::GuidingText
        ]
    );
    for (scope, want) in [
        (Eligibility::Games, vec![1]),
        (Eligibility::Analysis, vec![2]),
        (Eligibility::GamesAndAnalysis, vec![1, 2]),
    ] {
        let mut ids = vec![];
        stream_playable_records(Path::new(&a), scope, &c, |native| {
            eprintln!("native coverage: {:?}", native.coverage);
            let r = native.record;
            let id = r
                .attributes
                .provenance
                .as_ref()
                .and_then(|p| p.source_record())
                .unwrap()
                .0;
            assert_eq!(r.game.header.id.0, id);
            assert_eq!(r.game.line.moves.len(), 2);
            if id == 1 {
                assert_eq!(r.attributes.names[0].last.as_deref(), Some("Morphy"));
                assert_eq!(r.attributes.names[0].first.as_deref(), Some("Paul"));
                assert_eq!(r.game.header.white_elo, Fact::Value(2600));
                assert_eq!(r.game.header.black_elo, Fact::Value(2500));
            } else {
                assert_eq!(r.attributes.kind, RecordKind::Analysis);
                assert_eq!(r.game.header.white_elo, Fact::Missing);
                assert_eq!(r.game.header.black_elo, Fact::Missing);
            }
            if scope == Eligibility::GamesAndAnalysis {
                records.push(r);
            }
            ids.push(id);
            Ok(())
        })?;
        assert_eq!(ids, want);
    }
    if let Some(p) = out_path {
        serde_json::to_writer(std::fs::File::create(p)?, &records)?;
    }
    println!("native record-kind and typed metadata fixture passed");
    Ok(())
}
