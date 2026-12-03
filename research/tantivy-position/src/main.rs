//! Disk-backed Tantivy exact-position candidate index, one document per game.
use plybyte_core::*;
use plybyte_index_lab::{
    replay_exact_candidates, visit_position_keys, Index as ChessIndex, Source,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::BufReader,
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use tantivy::{
    collector::DocSetCollector,
    query::TermQuery,
    schema::{Field, IndexRecordOption, Schema, FAST, INDEXED},
    Index, IndexReader, ReloadPolicy, TantivyDocument, Term,
};
type Any<T> = std::result::Result<T, Box<dyn std::error::Error>>;
struct Scratch(PathBuf);
impl Scratch {
    fn new(root: &Path) -> Any<Self> {
        let p = root.join(format!(
            "p3-tantivy-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        fs::create_dir(&p)?;
        Ok(Self(p))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
struct Mem {
    id: SnapshotId,
    games: BTreeMap<GameId, Game>,
}
impl Source for Mem {
    fn id(&self) -> SnapshotId {
        self.id
    }
    fn game(&self, id: GameId, c: &Cancel) -> Result<Game> {
        c.check()?;
        self.games.get(&id).cloned().ok_or(Error::NotFound)
    }
    fn header(&self, id: GameId) -> Result<Header> {
        self.games
            .get(&id)
            .map(|g| g.header.clone())
            .ok_or(Error::NotFound)
    }
}
struct Candidate {
    reader: IndexReader,
    key: Field,
    id: SnapshotId,
}
impl Candidate {
    fn open(path: &Path, id: SnapshotId) -> Any<Self> {
        let stored: SnapshotId =
            serde_json::from_slice(&fs::read(path.join("plybyte-snapshot.json"))?)?;
        if stored != id {
            return Err(Error::Conflict.into());
        }
        let index = Index::open_in_dir(path)?;
        let key = index.schema().get_field("position")?;
        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()?;
        Ok(Self { reader, key, id })
    }
    fn ids(&self, start: &Start, c: &Cancel) -> Any<Vec<GameId>> {
        c.check()?;
        let key = ChessIndex::compact_key(start)?;
        let searcher = self.reader.searcher();
        let term = TermQuery::new(
            Term::from_field_bytes(self.key, &key),
            IndexRecordOption::Basic,
        );
        let matches = searcher.search(&term, &DocSetCollector)?;
        c.check()?;
        let columns = searcher
            .segment_readers()
            .iter()
            .map(|r| r.fast_fields().u64("game_id"))
            .collect::<tantivy::Result<Vec<_>>>()?;
        let mut ids = Vec::with_capacity(matches.len());
        for addr in matches {
            c.check()?;
            let column = columns
                .get(addr.segment_ord as usize)
                .ok_or("bad segment ordinal")?;
            let id = column.first(addr.doc_id).ok_or("missing game ID")?;
            ids.push(GameId(id));
        }
        ids.sort_unstable();
        ids.dedup();
        Ok(ids)
    }
    fn query(&self, src: &impl Source, q: &Query, c: &Cancel) -> Any<Vec<Row>> {
        if src.id() != self.id {
            return Err(Error::Conflict.into());
        }
        let Some(PositionQuery {
            position: Position::Exact(start),
            ..
        }) = &q.position
        else {
            return Err(Error::Unsupported("Tantivy screen exact only").into());
        };
        Ok(replay_exact_candidates(src, q, self.ids(start, c)?, c)?)
    }
}
fn build(path: &Path, src: &Mem, c: &Cancel) -> Any<u64> {
    let mut schema = Schema::builder();
    let key = schema.add_bytes_field("position", INDEXED);
    let id = schema.add_u64_field("game_id", FAST);
    let index = Index::create_in_dir(path, schema.build())?;
    let mut writer = index.writer_with_num_threads::<TantivyDocument>(1, 32 * 1024 * 1024)?;
    let mut entries = 0;
    for g in src.games.values() {
        c.check()?;
        let mut unique = BTreeSet::new();
        visit_position_keys(g, Scope::AllVariations, c, |k| {
            unique.insert(k);
            Ok(())
        })?;
        let mut doc = TantivyDocument::default();
        doc.add_u64(id, g.header.id.0);
        entries += unique.len() as u64;
        for k in unique {
            doc.add_bytes(key, k.to_vec());
        }
        writer.add_document(doc)?;
    }
    writer.commit()?;
    writer.wait_merging_threads()?;
    fs::write(
        path.join("plybyte-snapshot.json"),
        serde_json::to_vec(&src.id)?,
    )?;
    Ok(entries)
}
fn size(path: &Path) -> Any<u64> {
    let mut total = 0;
    for e in fs::read_dir(path)? {
        let e = e?;
        if e.file_type()?.is_file() {
            total += e.metadata()?.len();
        }
    }
    Ok(total)
}
fn run(games: Vec<Game>, root: &Path, samples: usize) -> Any<serde_json::Value> {
    let c = Cancel::default();
    let id = SnapshotId {
        source: [58; 16],
        generation: 1,
    };
    let q = |start, filter, scope, occurrences| Query {
        filter,
        position: Some(PositionQuery {
            position: Position::Exact(start),
            scope,
            occurrences,
        }),
        sort: Sort::Id,
    };
    let g = games
        .iter()
        .max_by_key(|g| g.line.moves.len())
        .ok_or("empty games")?;
    let mut b = g.start.board()?;
    for n in &g.line.moves {
        let m = gigachess::Move::from_word(n.word);
        if m.is_null() {
            b.make_null_move_hashed()?;
        } else {
            b.play(m)?;
        }
    }
    let rare = Start::Board96(b.to_board96()?.to_vec());
    let queries = [
        q(
            Start::Standard,
            Filter::All,
            Scope::AllVariations,
            Occurrences::All,
        ),
        q(rare, Filter::All, Scope::AllVariations, Occurrences::All),
        q(
            Start::Standard,
            Filter::Result(GameResult::Draw),
            Scope::AllVariations,
            Occurrences::All,
        ),
        q(
            Start::Standard,
            Filter::All,
            Scope::Mainline,
            Occurrences::FirstPerGame,
        ),
        q(
            Start::Fen {
                fen: "4k3/8/8/8/8/8/8/4K3 w - - 0 1".into(),
                chess960: false,
            },
            Filter::All,
            Scope::AllVariations,
            Occurrences::All,
        ),
    ];
    let expected = queries
        .iter()
        .map(|q| plybyte_conformance::query(&games, q, &c))
        .collect::<Result<Vec<_>>>()?;
    let n = games.len();
    let src = Mem {
        id,
        games: games.into_iter().map(|g| (g.header.id, g)).collect(),
    };
    assert_eq!(src.games.len(), n);
    let scratch = Scratch::new(root)?;
    let t = Instant::now();
    let entries = build(&scratch.0, &src, &c)?;
    let build_ns = t.elapsed().as_nanos() as u64;
    let file_bytes = size(&scratch.0)?;
    let t = Instant::now();
    let candidate = Candidate::open(&scratch.0, id)?;
    let reopen_ns = t.elapsed().as_nanos() as u64;
    let mut workloads = vec![];
    for (q, expected) in queries.iter().zip(expected) {
        let Some(PositionQuery {
            position: Position::Exact(start),
            ..
        }) = &q.position
        else {
            unreachable!()
        };
        let ids = candidate.ids(start, &c)?;
        assert_eq!(candidate.query(&src, q, &c)?, expected);
        let mut candidate_ns = vec![];
        let mut full_ns = vec![];
        for _ in 0..samples {
            let t = Instant::now();
            let got = candidate.ids(start, &c)?;
            candidate_ns.push(t.elapsed().as_nanos() as u64);
            assert_eq!(got, ids);
            let t = Instant::now();
            let got = candidate.query(&src, q, &c)?;
            full_ns.push(t.elapsed().as_nanos() as u64);
            assert_eq!(got, expected);
        }
        workloads.push(serde_json::json!({"query":q,"candidate_games":ids.len(),"matching_games":expected.len(),"candidate_ns":candidate_ns,"full_ns":full_ns}));
    }
    let mut stale = id;
    stale.generation += 1;
    assert!(Candidate::open(&scratch.0, stale).is_err());
    let cancelled = Cancel::default();
    cancelled.cancel();
    assert!(candidate.query(&src, &queries[0], &cancelled).is_err());
    Ok(
        serde_json::json!({"engine":"tantivy-0.22.1","representation":"one document per game; multivalued 40-byte exact position terms; fast u64 game ID; full candidate replay","games":n,"distinct_game_position_pairs":entries,"file_bytes":file_bytes,"build_ns":build_ns,"reopen_ns":reopen_ns,"workloads":workloads,"limitations":"candidate collector materializes all matching documents; no bounded page, persisted aggregate, metadata index or atomic cross-store publication; warm source in RAM; manifest is experimental, not crash-qualified"}),
    )
}
fn main() -> Any<()> {
    let mut a = std::env::args().skip(1);
    let root = PathBuf::from(a.next().ok_or("scratch directory")?);
    let synthetic = a.any(|v| v == "--fixture");
    let games = if synthetic {
        plybyte_conformance::fixtures::semantic_games()?
    } else {
        let mut games = vec![];
        plybyte_core::pgn::read_pgn(
            BufReader::new(std::io::stdin().lock()),
            &Cancel::default(),
            |g| {
                if games.len() >= 25000 {
                    return Err(Error::Invalid("screen limited to 25000 games".into()));
                }
                games.push(g);
                Ok(())
            },
        )?;
        games
    };
    println!("{}", serde_json::to_string_pretty(&run(games, &root, 30)?)?);
    Ok(())
}
#[test]
fn physical_candidate_reopen_conformance() {
    let games = plybyte_conformance::fixtures::semantic_games().unwrap();
    run(games, &std::env::temp_dir(), 2).unwrap();
}

#[test]
fn all_shared_exact_queries_match_oracle() {
    let games = plybyte_conformance::fixtures::semantic_games().unwrap();
    let queries = plybyte_conformance::fixtures::semantic_queries(&games);
    let scratch = Scratch::new(&std::env::temp_dir()).unwrap();
    let c = Cancel::default();
    let id = SnapshotId {
        source: [95; 16],
        generation: 3,
    };
    let source = Mem {
        id,
        games: games.iter().map(|g| (g.header.id, g.clone())).collect(),
    };
    build(&scratch.0, &source, &c).unwrap();
    let candidate = Candidate::open(&scratch.0, id).unwrap();
    let mut checked = 0;
    for q in queries {
        if !matches!(
            &q.position,
            Some(PositionQuery {
                position: Position::Exact(_),
                ..
            })
        ) {
            continue;
        }
        assert_eq!(
            candidate.query(&source, &q, &c).unwrap(),
            plybyte_conformance::query(&games, &q, &c).unwrap()
        );
        checked += 1;
    }
    assert!(checked >= 10, "too few shared exact queries: {checked}");
}
