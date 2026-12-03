//! Sparse singleton pages keyed by their final fingerprint. Each collision group is indivisible.
use super::*;
const PAGE_ENTRIES: usize = 128;
pub(super) fn write_pages(
    mut entries: Vec<(u64, Hit)>,
    cancel: &Cancel,
    mut write: impl FnMut(&[u8], &[u8]) -> Result<()>,
) -> Result<u64> {
    entries.sort_unstable_by_key(|(fp, _)| *fp);
    let mut pages = 0;
    let mut begin = 0;
    while begin < entries.len() {
        cancel.check()?;
        let mut end = (begin + PAGE_ENTRIES).min(entries.len());
        while end < entries.len() && entries[end - 1].0 == entries[end].0 {
            end += 1;
        }
        let mut bytes = Vec::new();
        for (fp, h) in &entries[begin..end] {
            cancel.check()?;
            bytes.extend(fp.to_be_bytes());
            let value = pack(std::slice::from_ref(h));
            put(value.len() as u64, &mut bytes);
            bytes.extend(value);
            if bytes.len() > MAX_BLOCK {
                return Err(Error::Invalid("singleton collision page too large".into()));
            }
        }
        write(&prefix(3, &entries[end - 1].0.to_be_bytes()), &bytes)?;
        pages += 1;
        begin = end;
    }
    Ok(pages)
}
pub(super) fn lookup(
    read: &impl DiskRead,
    source: &impl Source,
    key: &Key,
    bits: u8,
    cancel: &Cancel,
) -> Result<Option<Hit>> {
    let wanted = key.fingerprint(bits);
    let lower = prefix(3, &wanted.to_be_bytes());
    let mut found = None;
    // First page whose upper fingerprint is >= wanted. Collisions never span pages.
    read.scan(&lower, &[4], &mut |k, v| {
        cancel.check()?;
        if k.len() != 9 || k[0] != 3 || v.is_empty() || v.len() > MAX_BLOCK {
            return Err(err("bad singleton page"));
        }
        let upper = u64::from_be_bytes(k[1..].try_into().unwrap());
        let mut at = 0;
        let mut previous = None;
        while at < v.len() {
            cancel.check()?;
            let fp = u64::from_be_bytes(
                v.get(at..at + 8)
                    .ok_or_else(|| err("short singleton fingerprint"))?
                    .try_into()
                    .unwrap(),
            );
            at += 8;
            if fp > upper || previous.is_some_and(|p| p > fp) {
                return Err(err("singleton ordering"));
            }
            previous = Some(fp);
            let len = usize::try_from(get(v, &mut at)?).map_err(|_| err("singleton length"))?;
            if len == 0 || len > MAX_BLOCK {
                return Err(err("singleton length"));
            }
            let end = at
                .checked_add(len)
                .ok_or_else(|| err("singleton length overflow"))?;
            let value = v.get(at..end).ok_or_else(|| err("short singleton value"))?;
            at = end;
            if fp != wanted {
                continue;
            }
            let mut hits = unpack(value, cancel)?;
            if hits.len() != 1 {
                return Err(err("singleton occurrence count"));
            }
            let h = hits.pop().unwrap();
            let g = source.game(h.game, cancel)?;
            if g.header.id != h.game {
                return Err(err("source id mismatch"));
            }
            let actual = key_at(&g, &h, cancel)?;
            if actual.fingerprint(bits) != fp {
                return Err(err("singleton fingerprint mismatch"));
            }
            if actual == *key {
                if found.is_some() {
                    return Err(err("duplicate verified singleton"));
                }
                found = Some(h);
            }
        }
        if previous != Some(upper) {
            return Err(err("singleton page boundary"));
        }
        Ok(false)
    })?;
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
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
    struct Records(BTreeMap<Vec<u8>, Vec<u8>>);
    impl DiskRead for Records {
        fn get(&self, k: &[u8], max: usize) -> Result<Option<Vec<u8>>> {
            self.0
                .get(k)
                .map(|v| {
                    if v.len() <= max {
                        Ok(v.clone())
                    } else {
                        Err(err("value limit"))
                    }
                })
                .transpose()
        }
        fn scan(&self, a: &[u8], b: &[u8], visit: &mut RecordVisitor<'_>) -> Result<()> {
            for (k, v) in self
                .0
                .range::<[u8], _>((std::ops::Bound::Included(a), std::ops::Bound::Excluded(b)))
            {
                if !visit(k, v)? {
                    break;
                }
            }
            Ok(())
        }
        fn scan_all(&self, visit: &mut RecordVisitor<'_>) -> Result<()> {
            for (k, v) in &self.0 {
                if !visit(k, v)? {
                    break;
                }
            }
            Ok(())
        }
    }
    #[test]
    fn singleton_pages_cover_all_fingerprints_and_large_collision_groups() {
        let c = Cancel::default();
        let id = SnapshotId {
            source: [73; 16],
            generation: 1,
        };
        let mut games = BTreeMap::new();
        let mut keys = BTreeSet::new();
        let mut seed = 9u64;
        while games.len() < 385 {
            let mut board = Board::startpos();
            for _ in 0..6 {
                let m = board.legal_moves();
                if m.is_empty() {
                    break;
                }
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                board.play(m[(seed >> 32) as usize % m.len()]).unwrap();
            }
            let key = Key::of(&board);
            if !keys.insert(key) {
                continue;
            }
            let mut g = plybyte_conformance::sample_game();
            g.header.id = GameId((games.len() + 1) as u64);
            g.header.mainline_plies = 0;
            g.start = Start::Board96(board.to_board96().unwrap().to_vec());
            g.line.moves.clear();
            games.insert(g.header.id, g);
        }
        let source = Mem { id, games };
        for bits in [0, 8, 64] {
            let mut records = Records(BTreeMap::new());
            let stats = build_disk(
                id,
                source.games.values().cloned(),
                &std::env::temp_dir(),
                BuildLimits {
                    max_scratch_bytes: 1024 * 1024,
                    max_partition_records: 2000,
                },
                bits,
                &c,
                |k, v| {
                    assert!(records.0.insert(k.to_vec(), v.to_vec()).is_none());
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(stats.singletons, 385);
            if bits == 0 {
                assert_eq!(stats.singleton_pages, 1);
            } else {
                assert!(stats.singleton_pages > 1);
            }
            let idx = DiskIndex::open_verified(&records, id, &c).unwrap();
            for (game_id, g) in &source.games {
                let q = Query {
                    filter: Filter::All,
                    position: Some(PositionQuery {
                        position: Position::Exact(g.start.clone()),
                        scope: Scope::AllVariations,
                        occurrences: Occurrences::All,
                    }),
                    sort: Sort::Id,
                };
                let rows = idx.query(&source, &q, &c).unwrap();
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].header.id, *game_id);
                assert_eq!(rows[0].hits.len(), 1);
            }
            let q = Query {
                filter: Filter::All,
                position: Some(PositionQuery {
                    position: Position::Exact(Start::Standard),
                    scope: Scope::AllVariations,
                    occurrences: Occurrences::All,
                }),
                sort: Sort::Id,
            };
            assert!(idx.query(&source, &q, &c).unwrap().is_empty());
        }
    }
}
