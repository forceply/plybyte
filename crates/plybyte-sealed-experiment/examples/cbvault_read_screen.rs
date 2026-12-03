//! Direct native competitor: public CBVault 0.3.0 random mainline retrieval.
//! Compare identical owned names/setup/move words, not annotation or indexed
//! search. Both paths construct the output inside the timing interval.
use cbvault::bridge::{Database, GameBuf};
use plybyte::cbvault_bridge::stream_projected_games;
use plybyte_core::*;
use plybyte_sealed_experiment::{ReadStrategy, Sealed};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{hint::black_box, path::Path, time::Instant};
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Debug, PartialEq, Eq, Serialize)]
struct Mainline {
    white: Option<String>,
    black: Option<String>,
    event: Option<String>,
    site: Option<String>,
    board: Vec<u8>,
    words: Vec<u16>,
}
fn packed(g: Game) -> Result<Mainline> {
    Ok(Mainline {
        white: g.header.white.name,
        black: g.header.black.name,
        event: g.header.event.name,
        site: g.header.site.name,
        board: g
            .start
            .board()?
            .to_board96()
            .map_err(|e| Error::Corrupt(e.to_string()))?
            .to_vec(),
        words: g.line.moves.into_iter().map(|n| n.word).collect(),
    })
}
fn native(db: &Database, id: u32, buf: &mut GameBuf) -> R<Mainline> {
    let g = db.game_with(id, buf, false)?;
    let name = |s: &str| (!s.is_empty()).then(|| s.to_owned());
    let b = if let Some(f) = g.start_fen {
        gigachess::fen::parse_fen(f).map_err(|e| Error::Corrupt(e.to_string()))?
    } else {
        gigachess::Board::startpos()
    };
    Ok(Mainline {
        white: name(g.white),
        black: name(g.black),
        event: name(g.event),
        site: name(g.site),
        board: b
            .to_board96()
            .map_err(|e| Error::Corrupt(e.to_string()))?
            .to_vec(),
        words: g.moves.to_vec(),
    })
}
fn main() -> R<()> {
    let a: Vec<_> = std::env::args().collect();
    let path = Path::new(&a[1]);
    let root = Path::new(&a[2]);
    let c = Cancel::default();
    let r = Sealed::open_with(root, ReadStrategy::Buffered)?;
    let mut mapping = Vec::new();
    let mut sha = Sha256::new();
    let report = stream_projected_games(path, &c, |id, g| {
        assert_eq!(g.header.id.0, mapping.len() as u64 + 1);
        mapping.push(u32::try_from(id.0).map_err(|e| Error::Invalid(e.to_string()))?);
        serde_json::to_writer(&mut sha, &g).map_err(|e| Error::Io(e.to_string()))?;
        sha.update(b"\n");
        Ok(())
    })?;
    assert_eq!(report.games, r.count());
    let mut actual = Sha256::new();
    r.stream(&c, &mut |g| {
        serde_json::to_writer(&mut actual, &g).map_err(|e| Error::Io(e.to_string()))?;
        actual.update(b"\n");
        Ok(())
    })?;
    let digest = format!("{:x}", sha.finalize());
    assert_eq!(digest, format!("{:x}", actual.finalize()));
    let db = Database::open(path)?;
    let mut buf = GameBuf::new();
    let mut seed = 20261203u64;
    let mut ids = Vec::new();
    for _ in 0..128 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        ids.push(seed % r.count() + 1);
    }
    for &id in &ids {
        assert_eq!(
            packed(r.game(GameId(id), &c)?)?,
            native(&db, mapping[id as usize - 1], &mut buf)?
        );
    }
    let mut samples: [Vec<u64>; 2] = std::array::from_fn(|_| Vec::new());
    let mut hashes = [Sha256::new(), Sha256::new()];
    for rep in 0..5 {
        for i in if rep % 2 == 0 { [0, 1] } else { [1, 0] } {
            for &id in &ids {
                let t = Instant::now();
                let v = black_box(if i == 0 {
                    native(&db, mapping[id as usize - 1], &mut buf)?
                } else {
                    packed(r.game(GameId(id), &c)?)?
                });
                samples[i].push(t.elapsed().as_nanos() as u64);
                serde_json::to_writer(&mut hashes[i], &v)?;
                hashes[i].update(b"\n");
            }
        }
    }
    let [a, b] = hashes.map(|h| format!("{:x}", h.finalize()));
    assert_eq!(a, b);
    println!(
        "{}",
        serde_json::json!({"games":report.games,"plies":report.plies,"canonical_sha256":digest,"timed_result_sha256":a,"cbvault_version":"0.3.0","cbvault_ns":samples[0],"packed_ns":samples[1],"scope":"same-runner warm random mainline reads, owned names+Board96+moves2, no annotation, no indexed search; CBVault reuses GameBuf, packed returns full owned Game then projects; full corpus identity checked separately"})
    );
    Ok(())
}
