//! Verified public CBVault mainline projection, not a lossless annotation importer.
use cbvault_format::game::{Eco, GameResult as NativeResult};
use plybyte::cbvault_bridge::stream_mainlines;
use plybyte_core::*;
use plybyte_sealed_experiment::{create_from_producer, Sealed};
use std::{path::Path, time::Instant};

fn entity(name: &str) -> Entity {
    Entity {
        id: None,
        name: (!name.is_empty()).then(|| name.to_owned()),
    }
}
fn elo(v: i32) -> Option<u16> {
    u16::try_from(v).ok().filter(|x| *x > 0)
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let path = Path::new(&args[1]);
    let dest = Path::new(&args[2]);
    let count: u64 = args[3].parse().expect("game count");
    let plies: u64 = args[4].parse().expect("ply count");
    let high_water: u64 = args[5].parse().expect("source slots");
    let sha = &args[6];
    assert_eq!(sha.len(), 64);
    let mut source = [0u8; 16];
    for (i, b) in source.iter_mut().enumerate() {
        *b = u8::from_str_radix(&sha[i * 2..i * 2 + 2], 16).expect("archive digest");
    }
    let cancel = Cancel::default();
    let db = cbvault::bridge::Database::open(path).map_err(|e| Error::Io(e.to_string()))?;
    let t = Instant::now();
    create_from_producer(
        dest,
        SnapshotId {
            source,
            generation: 1,
        },
        high_water,
        &cancel,
        |emit| {
            let report = stream_mainlines(path, false, &cancel, |r| {
                let h = db
                    .header_ref(
                        u32::try_from(r.source_record.0)
                            .map_err(|_| Error::Invalid("id".into()))?,
                    )
                    .map_err(|e| Error::Corrupt(e.to_string()))?;
                let d = h.played_date();
                let (w, b) = h.elo();
                let (round, sub) = h.round();
                let native_result = h.result();
                let result = match native_result {
                    NativeResult::WhiteWins | NativeResult::WhiteWinsForfeit => {
                        GameResult::WhiteWin
                    }
                    NativeResult::BlackWins | NativeResult::BlackWinsForfeit => {
                        GameResult::BlackWin
                    }
                    NativeResult::Draw | NativeResult::DrawForfeit => GameResult::Draw,
                    NativeResult::Line => GameResult::Unfinished,
                    _ => GameResult::Unknown,
                };
                let native_eco = h.eco();
                let eco = match native_eco {
                    Eco::Code { code, .. } if code < 500 => Some(format!(
                        "{}{:02}",
                        char::from(b'A' + (code / 100) as u8),
                        code % 100
                    )),
                    _ => None,
                };
                let start = match r.setup_fen {
                    Some(fen) => {
                        let board = gigachess::fen::parse_fen(fen)
                            .map_err(|e| Error::Invalid(e.to_string()))?;
                        Start::Board96(
                            board
                                .to_board96()
                                .map_err(|e| Error::Invalid(format!("{e:?}")))?
                                .to_vec(),
                        )
                    }
                    None => Start::Standard,
                };
                emit(Game {
                    header: Header {
                        id: r.source_record,
                        white: entity(r.white),
                        black: entity(r.black),
                        event: entity(r.event),
                        site: entity(r.site),
                        date: PartialDate {
                            year: (d.year() != 0).then_some(d.year()),
                            month: (d.month() != 0).then_some(d.month()),
                            day: (d.day() != 0).then_some(d.day()),
                        },
                        white_elo: elo(w),
                        black_elo: elo(b),
                        result,
                        eco,
                        round: (round > 0).then(|| {
                            if sub > 0 {
                                format!("{round}.{sub}")
                            } else {
                                round.to_string()
                            }
                        }),
                        tags: [
                            ("native_result".into(), format!("{native_result:?}")),
                            ("native_eco".into(), format!("{native_eco:?}")),
                        ]
                        .into(),
                        mainline_plies: u32::try_from(r.moves.len())
                            .map_err(|_| Error::Invalid("ply count".into()))?,
                    },
                    start,
                    line: Line {
                        initial_comments: vec![],
                        moves: r
                            .moves
                            .iter()
                            .map(|&word| Node {
                                word,
                                annotation: Annotation {
                                    before: vec![],
                                    after: vec![],
                                    nags: vec![],
                                },
                                alternatives: vec![],
                            })
                            .collect(),
                    },
                })
            })?;
            if report.games != count || report.plies != plies {
                return Err(Error::Corrupt(format!("corpus counts: {report:?}")));
            }
            Ok(())
        },
    )?;
    let elapsed = t.elapsed().as_nanos();
    let sealed = Sealed::open(dest)?;
    let verify_start = Instant::now();
    assert_eq!(sealed.verify(&cancel)?.games, count);
    let verify = verify_start.elapsed().as_nanos();
    println!("{{\"fixture\":\"cbvault-mainline-projection\",\"games\":{count},\"plies\":{plies},\"archive_sha256\":\"{sha}\",\"seal_ns\":{elapsed},\"verify_ns\":{verify}}}");
    Ok(())
}
