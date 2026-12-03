//! Bounded 10M-record capacity test from repeated verified source records.
//! Never report this as ten million distinct historical games or rank it
//! against a competitor's distinct-corpus benchmark.
use plybyte_core::*;
use plybyte_sealed_experiment::{create_from_producer, ReadStrategy, Sealed};
use sha2::{Digest, Sha256};
use std::{path::Path, time::Instant};
fn hash(h: &mut Sha256, g: &Game) -> Result<()> {
    serde_json::to_writer(&mut *h, g).map_err(|e| Error::Io(e.to_string()))?;
    h.update(b"\n");
    Ok(())
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args().collect();
    let base = Sealed::open_with(Path::new(&a[1]), ReadStrategy::Buffered)?;
    let dest = Path::new(&a[2]);
    let repeats: u64 = a[3].parse()?;
    let count = base
        .count()
        .checked_mul(repeats)
        .filter(|n| *n > 0)
        .ok_or("bad count")?;
    let c = Cancel::default();
    let mut source_hash = Sha256::new();
    base.stream(&c, &mut |g| hash(&mut source_hash, &g))?;
    let source_sha = format!("{:x}", source_hash.finalize());
    let h = Sha256::digest(format!("repeated-v1:{source_sha}:{repeats}").as_bytes());
    let mut source = [0u8; 16];
    source.copy_from_slice(&h[..16]);
    let mut id = 0u64;
    let mut plies = 0u64;
    let mut expected = Sha256::new();
    let t = Instant::now();
    create_from_producer(
        dest,
        SnapshotId {
            source,
            generation: 1,
        },
        count,
        &c,
        |emit| {
            for _ in 0..repeats {
                base.stream(&c, &mut |mut g| {
                    id += 1;
                    g.header.id = GameId(id);
                    plies += u64::from(g.header.mainline_plies);
                    hash(&mut expected, &g)?;
                    emit(g)
                })?;
            }
            assert_eq!(id, count);
            Ok(())
        },
    )?;
    let seal_ns = t.elapsed().as_nanos();
    let t = Instant::now();
    let r = Sealed::open_with(dest, ReadStrategy::Buffered)?;
    let open_ns = t.elapsed().as_nanos();
    assert_eq!(r.count(), count);
    let t = Instant::now();
    assert_eq!(r.verify(&c)?.games, count);
    let verify_ns = t.elapsed().as_nanos();
    let mut actual = Sha256::new();
    let mut scanned = 0u64;
    let t = Instant::now();
    r.stream(&c, &mut |g| {
        scanned += 1;
        assert_eq!(g.header.id.0, scanned);
        hash(&mut actual, &g)
    })?;
    let stream_ns = t.elapsed().as_nanos();
    assert_eq!(scanned, count);
    let digest = format!("{:x}", actual.finalize());
    assert_eq!(digest, format!("{:x}", expected.finalize()));
    let mut seed = 20261203u64;
    let mut samples = Vec::new();
    for _ in 0..128 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let id = seed % count + 1;
        let t = Instant::now();
        let g = r.game(GameId(id), &c)?;
        samples.push(t.elapsed().as_nanos() as u64);
        let mut original = base.game(base.game_id_at((id - 1) % base.count())?, &c)?;
        original.header.id = GameId(id);
        assert_eq!(g, original);
    }
    let q = Query {
        filter: Filter::All,
        position: None,
        sort: Sort::YearDescending,
    };
    let p = PageRequest {
        limit: 50,
        after: None,
        exact_total: true,
    };
    let t = Instant::now();
    let result = r.query(&q, &p, &c)?;
    let query_ns = t.elapsed().as_nanos();
    assert_eq!(result.exact_total, Some(count));
    // Repeated collection must sort the same as an expanded top window:
    // build expected top 50 by merging the base top 50 from each repetition.
    let top = base.query(&q, &p, &c)?;
    let mut expected_rows = Vec::new();
    for i in 0..repeats {
        for mut row in top.rows.clone() {
            let ordinal = row.header.id.0;
            assert_eq!(base.game_id_at(ordinal - 1)?.0, ordinal);
            row.header.id = GameId(i * base.count() + ordinal);
            expected_rows.push(row)
        }
    }
    expected_rows.sort_by_key(|r| {
        (
            r.header.date.year.is_none(),
            u16::MAX - r.header.date.year.unwrap_or(0),
            r.header.id.0,
        )
    });
    expected_rows.truncate(50);
    assert_eq!(result.rows, expected_rows);
    println!(
        "{}",
        serde_json::json!({"fixture":"repeated-canonical-stress-v1","base_games":base.count(),"repetitions":repeats,"games":count,"plies":plies,"base_canonical_sha256":source_sha,"canonical_sha256":digest,"seal_ns":seal_ns,"open_ns":open_ns,"verify_ns":verify_ns,"stream_digest_ns":stream_ns,"exact_sorted_first_page_ns":query_ns,"random_game_ns":samples,"scope":"repeated real source records with fresh monotonic IDs; capacity/identity test only; warm OS cache not controlled; not distinct games or competitive ranking"})
    );
    Ok(())
}
