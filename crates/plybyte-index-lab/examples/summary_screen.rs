//! Public corpus ablation; identical query semantics, physical isolated summary tables.
use heed::{types::Bytes, Database, EnvOpenOptions};
use plybyte_core::*;
use plybyte_index_lab::{advanced::*, MaterialRange, Pattern};
use std::{
    fs,
    io::BufReader,
    path::{Path, PathBuf},
    time::Instant,
};
type Any<T> = std::result::Result<T, Box<dyn std::error::Error>>;
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[derive(Clone, Copy, Debug)]
enum Layout {
    Ever,
    Masks,
    Full,
    Compact,
    CompactFast,
    SparseFast,
    CompactEarly,
}
impl Layout {
    fn encode(self, full: &FragmentSummary, early: &EarlySummary) -> Vec<u8> {
        match self {
            Self::Ever => full.encode()[..96].to_vec(),
            Self::Masks => full.encode()[..192].to_vec(),
            Self::Full => full.encode().to_vec(),
            Self::Compact | Self::CompactFast => full.encode_compact(),
            Self::SparseFast => full.encode_sparse(),
            Self::CompactEarly => {
                let mut v = full.encode_compact();
                v.extend_from_slice(&early.encode());
                v
            }
        }
    }
    fn candidate(self, v: &[u8], q: &CompiledFragment) -> Result<bool> {
        match self {
            Self::Ever => FragmentSummary::may_match_ever(v, q),
            Self::Masks => FragmentSummary::may_match_masks(v, q),
            Self::Full => Ok(FragmentSummary::decode(v)?.may_match(q)),
            Self::Compact => Ok(FragmentSummary::decode_compact(v)?.may_match(q)),
            Self::CompactFast => FragmentSummary::may_match_compact_verified(v, q),
            Self::SparseFast => FragmentSummary::may_match_sparse_verified(v, q),
            Self::CompactEarly => {
                let n = v
                    .len()
                    .checked_sub(EarlySummary::BYTES)
                    .ok_or(Error::Corrupt("early extension".into()))?;
                let early = EarlySummary::decode(&v[n..])?;
                Ok(early.may_match(q).unwrap_or(true)
                    && FragmentSummary::may_match_compact_verified(&v[..n], q)?)
            }
        }
    }
}
fn cases() -> Vec<(&'static str, FragmentQuery)> {
    let q = |text: &str| FragmentQuery {
        look_for: parse_fragment(text).unwrap(),
        ..Default::default()
    };
    vec![
        (
            "initial",
            FragmentQuery {
                last: 1,
                ..q("Pe2")
            },
        ),
        (
            "opening-last1",
            FragmentQuery {
                last: 1,
                ..q("Pe4 pe5 Nf3")
            },
        ),
        (
            "opening-last2",
            FragmentQuery {
                last: 2,
                ..q("Pe4 pe5 Nf3")
            },
        ),
        ("rare-bishop", q("Bh7")),
        (
            "mirrors",
            FragmentQuery {
                horizontal: true,
                vertical: true,
                ..q("Bh7")
            },
        ),
        (
            "rare-early",
            FragmentQuery {
                last: 10,
                ..q("Bh7")
            },
        ),
        (
            "strict-castle",
            FragmentQuery {
                first: 10,
                last: 10,
                ..q("Kg1")
            },
        ),
        (
            "or-exclude-persist",
            FragmentQuery {
                either: parse_fragment("Nf3").unwrap(),
                exclude: parse_fragment("Pe2").unwrap(),
                first: 2,
                last: 10,
                length: 2,
                scope: Scope::AllVariations,
                ..q("Bc4")
            },
        ),
        (
            "exclude-only",
            FragmentQuery {
                exclude: parse_fragment("Xd5 xd5").unwrap(),
                length: 2,
                ..Default::default()
            },
        ),
        (
            "exclude-stable-pawns",
            FragmentQuery {
                exclude: parse_fragment("Pa2 ph7").unwrap(),
                ..Default::default()
            },
        ),
        (
            "endgame",
            FragmentQuery {
                first: 30,
                last: 80,
                ..q("Kd5 ke6")
            },
        ),
        (
            "colour-joker-or",
            FragmentQuery {
                either: parse_fragment("Xh7 xa2").unwrap(),
                first: 1,
                last: 10,
                horizontal: true,
                scope: Scope::AllVariations,
                ..Default::default()
            },
        ),
    ]
}
fn run(games: &[Game], root: &Path, samples: usize) -> Any<serde_json::Value> {
    let c = Cancel::default();
    let scratch = Scratch(plybyte_index_lab::create_scratch_dir(root, "p3-summary")?);
    let t = Instant::now();
    let summaries = games
        .iter()
        .map(|g| EarlySummary::build(g, &c))
        .collect::<Result<Vec<_>>>()?;
    let summary_build_ns = t.elapsed().as_nanos() as u64;
    let mut expected = vec![];
    for (name, q) in cases() {
        let f = CompiledFragment::new(q)?;
        let (ids, d) = replay_memberships(games.iter(), &f, &Filter::All, &c)?;
        expected.push((name, f, ids, d.work));
    }
    let mut layouts = vec![];
    for layout in [
        Layout::Ever,
        Layout::Masks,
        Layout::Full,
        Layout::Compact,
        Layout::CompactFast,
        Layout::SparseFast,
        Layout::CompactEarly,
    ] {
        let path = scratch.0.join(format!("{layout:?}"));
        fs::create_dir(&path)?;
        let t = Instant::now();
        let mut payload = 0usize;
        let mut min = usize::MAX;
        let mut max = 0usize;
        // SAFETY: exclusively owned fresh temporary directory.
        let env = unsafe {
            EnvOpenOptions::new()
                .map_size(64 * 1024 * 1024)
                .max_dbs(1)
                .open(&path)?
        };
        let mut tx = env.write_txn()?;
        let table: Database<Bytes, Bytes> = env.create_database(&mut tx, None)?;
        for (g, (full, early)) in games.iter().zip(&summaries) {
            let v = layout.encode(full, early);
            payload += v.len();
            min = min.min(v.len());
            max = max.max(v.len());
            table.put(&mut tx, &g.header.id.0.to_be_bytes(), &v)?;
        }
        tx.commit()?;
        env.force_sync()?;
        let write_ns = t.elapsed().as_nanos() as u64;
        env.prepare_for_closing().wait();
        let file_bytes = fs::metadata(path.join("data.mdb"))?.len();
        // SAFETY: immutable private directory and previous handles closed.
        let env = unsafe {
            EnvOpenOptions::new()
                .flags(heed::EnvFlags::READ_ONLY)
                .open(&path)?
        };
        let tx = env.read_txn()?;
        let table: Database<Bytes, Bytes> = env.open_database(&tx, None)?.ok_or("table")?;
        // Check every encoded record in this same pinned read transaction
        // before using the fragment-only fast path. Verify losslessness
        // against the input's original full summary, not a second encoding.
        let t = Instant::now();
        for (item, (g, (full, early))) in table.iter(&tx)?.zip(games.iter().zip(&summaries)) {
            let (k, v) = item?;
            assert_eq!(k, g.header.id.0.to_be_bytes());
            match layout {
                Layout::CompactFast => {
                    assert_eq!(FragmentSummary::decode_compact(v)?.encode(), full.encode())
                }
                Layout::SparseFast => {
                    assert_eq!(FragmentSummary::decode_sparse(v)?.encode(), full.encode())
                }
                Layout::CompactEarly => {
                    let n = v.len() - EarlySummary::BYTES;
                    assert_eq!(
                        FragmentSummary::decode_compact(&v[..n])?.encode(),
                        full.encode()
                    );
                    assert_eq!(EarlySummary::decode(&v[n..])?.encode(), early.encode());
                }
                _ => assert_eq!(v, layout.encode(full, early)),
            }
        }
        assert_eq!(table.len(&tx)?, games.len() as u64);
        let verify_ns = t.elapsed().as_nanos() as u64;
        let mut workloads = vec![];
        for (name, q, ids, _) in &expected {
            let mut scan_ns = vec![];
            let mut replay_ns = vec![];
            let mut bodies = 0;
            let mut work = Work::default();
            for _ in 0..samples {
                let t = Instant::now();
                let mut candidates = Vec::new();
                for item in table.iter(&tx)? {
                    let (k, v) = item?;
                    c.check()?;
                    if k.len() != 8 {
                        return Err("key length".into());
                    }
                    if layout.candidate(v, q)? {
                        candidates.push(GameId(u64::from_be_bytes(k.try_into()?)));
                    }
                }
                scan_ns.push(t.elapsed().as_nanos() as u64);
                bodies = candidates.len();
                let t = Instant::now();
                let mut got = vec![];
                work = Work::default();
                for id in candidates {
                    let i = games
                        .binary_search_by_key(&id, |g| g.header.id)
                        .map_err(|_| "missing game")?;
                    if q.matches(&games[i], &c, &mut work)? {
                        got.push(id);
                    }
                }
                replay_ns.push(t.elapsed().as_nanos() as u64);
                assert_eq!(&got, ids, "{name} {layout:?}");
            }
            workloads.push(serde_json::json!({"case":name,"matches":ids.len(),"candidates":bodies,"scan_ns":scan_ns,"replay_ns":replay_ns,"replayed_moves":work.moves_replayed}));
        }
        drop(tx);
        env.prepare_for_closing().wait();
        layouts.push(serde_json::json!({"layout":format!("{layout:?}"),"payload_bytes":payload,"min_record_bytes":min,"max_record_bytes":max,"physical_file_bytes":file_bytes,"write_sync_ns":write_ns,"pre_scan_verify_ns":verify_ns,"workloads":workloads}));
        fs::remove_dir_all(path)?;
    }
    // Quantify material/pawn pruning; exact pattern matching is independently
    // checked in existing pattern conformance tests. Full and compact are lossless.
    let patterns = [
        (
            "queenless",
            Pattern {
                material: vec![
                    MaterialRange {
                        color: 0,
                        role: 4,
                        min: 0,
                        max: 0,
                    },
                    MaterialRange {
                        color: 1,
                        role: 4,
                        min: 0,
                        max: 0,
                    },
                ],
                ..Default::default()
            },
        ),
        (
            "eight-white-pawns",
            Pattern {
                material: vec![MaterialRange {
                    color: 0,
                    role: 0,
                    min: 8,
                    max: 8,
                }],
                ..Default::default()
            },
        ),
        (
            "white-pawn-structure-e4",
            Pattern {
                pawns: [Some(0x000000001000ef00), None],
                ..Default::default()
            },
        ),
        (
            "no-white-rook",
            Pattern {
                material: vec![MaterialRange {
                    color: 0,
                    role: 3,
                    min: 0,
                    max: 0,
                }],
                ..Default::default()
            },
        ),
    ];
    let mut pattern_candidates = vec![];
    for (name, p) in patterns {
        let mut count = 0;
        for (full, _) in &summaries {
            let compact = FragmentSummary::decode_compact(&full.encode_compact())?;
            let yes = full.may_match_pattern(&p)?;
            assert_eq!(yes, compact.may_match_pattern(&p)?);
            count += usize::from(yes);
        }
        pattern_candidates.push(
            serde_json::json!({"case":name,"candidates":count,"no_summary_candidates":games.len()}),
        );
    }
    Ok(
        serde_json::json!({"games":games.len(),"summary_build_with_early_ns":summary_build_ns,"layouts":layouts,"pattern_candidates":pattern_candidates,"limitations":"isolated bundled heed LMDB summary tables; not marginal bytes in official native store; warm scan plus borrowed in-memory body replay; fixed order, separate samples, no paired hardware-normalized ranking"}),
    )
}
fn main() -> Any<()> {
    let root = PathBuf::from(std::env::args().nth(1).ok_or("scratch root")?);
    let mut games = vec![];
    plybyte_core::pgn::read_pgn(
        BufReader::new(std::io::stdin().lock()),
        &Cancel::default(),
        |g| {
            if games.len() >= 25000 {
                return Err(Error::Invalid("25k cap".into()));
            }
            games.push(g);
            Ok(())
        },
    )?;
    if games.is_empty() || games.windows(2).any(|g| g[0].header.id >= g[1].header.id) {
        return Err("empty or unordered input".into());
    }
    println!("{}", serde_json::to_string_pretty(&run(&games, &root, 3)?)?);
    Ok(())
}
#[test]
fn all_summary_layouts_match_fixture() {
    let games = plybyte_conformance::fixtures::semantic_games().unwrap();
    run(&games, &std::env::temp_dir(), 1).unwrap();
}
