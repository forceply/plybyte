//! Sparse singleton pages keyed by their final fingerprint. Each collision group is indivisible.
use super::*;
pub(super) fn write_pages(
    mut entries: Vec<(u64, u64, Hit)>,
    bits: u8,
    page_entries: usize,
    cancel: &Cancel,
    mut write: impl FnMut(&[u8], &[u8]) -> Result<()>,
) -> Result<u64> {
    entries.sort_unstable_by_key(|(fp, suffix, _)| (*fp, *suffix));
    let mut pages = 0;
    let mut begin = 0;
    while begin < entries.len() {
        cancel.check()?;
        let mut end = (begin + page_entries).min(entries.len());
        while end < entries.len() && entries[end - 1].0 == entries[end].0 {
            end += 1;
        }
        let mut bytes = Vec::new();
        // First absolute fingerprint, then unsigned deltas. Self-delimiting hit
        // fields avoid a separate length byte and temporary allocation per reference.
        bytes.extend(entries[begin].0.to_be_bytes());
        let mut prev = entries[begin].0;
        for (fp, suffix, h) in &entries[begin..end] {
            cancel.check()?;
            put(fp - prev, &mut bytes);
            prev = *fp;
            if bits == 128 {
                bytes.extend(suffix.to_be_bytes());
            }
            put(h.game.0, &mut bytes);
            put(h.ply.into(), &mut bytes);
            put(h.variation.len() as u64, &mut bytes);
            for &p in &h.variation {
                put(p.into(), &mut bytes);
            }
            put(h.next.map_or(0, |m| u64::from(m) + 1), &mut bytes);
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
    let (wanted, wanted_suffix) = if bits == 128 {
        key.fingerprint128()
    } else {
        (key.fingerprint(bits), 0)
    };
    let lower = prefix(3, &wanted.to_be_bytes());
    let mut found = None;
    // First page whose upper fingerprint is >= wanted. Collisions never span pages.
    read.scan(&lower, &[4], &mut |k: &[u8], v: &[u8]| {
        cancel.check()?;
        if k.len() != 9 || k[0] != 3 || v.is_empty() || v.len() > MAX_BLOCK {
            return Err(err("bad singleton page"));
        }
        let upper = u64::from_be_bytes(k[1..].try_into().unwrap());
        if v.len() < 9 {
            return Err(err("short singleton page"));
        }
        let mut at = 8;
        let mut fp = u64::from_be_bytes(v[..8].try_into().unwrap());
        let mut seen = 0usize;
        while at < v.len() {
            cancel.check()?;
            let delta = get(v, &mut at)?;
            if seen == 0 && delta != 0 {
                return Err(err("first singleton delta"));
            }
            fp = fp
                .checked_add(delta)
                .ok_or_else(|| err("singleton fingerprint overflow"))?;
            if fp > upper {
                return Err(err("singleton ordering"));
            }
            seen += 1;
            let suffix = if bits == 128 {
                let data = v
                    .get(at..at + 8)
                    .ok_or_else(|| err("short 128-bit fingerprint"))?;
                at += 8;
                u64::from_be_bytes(data.try_into().unwrap())
            } else {
                0
            };
            let candidate = fp == wanted && suffix == wanted_suffix;
            let game = GameId(get(v, &mut at)?);
            let ply = u32::try_from(get(v, &mut at)?).map_err(|_| err("singleton ply"))?;
            let n = get(v, &mut at)?;
            if n > 256 || !n.is_multiple_of(2) {
                return Err(err("singleton path length"));
            }
            let mut variation = Vec::new();
            for _ in 0..n {
                let p = u32::try_from(get(v, &mut at)?).map_err(|_| err("singleton path"))?;
                if candidate {
                    variation.push(p);
                }
            }
            let m = get(v, &mut at)?;
            let next = if m == 0 {
                None
            } else {
                Some(u16::try_from(m - 1).map_err(|_| err("singleton move"))?)
            };
            if !candidate {
                continue;
            }
            let h = Hit {
                game,
                ply,
                variation,
                next,
            };
            let g = source.game(h.game, cancel)?;
            if g.header.id != h.game {
                return Err(err("source id mismatch"));
            }
            let actual = key_at(&g, &h, cancel)?;
            if (if bits == 128 {
                actual.fingerprint128()
            } else {
                (actual.fingerprint(bits), 0)
            }) != (fp, suffix)
            {
                return Err(err("singleton fingerprint mismatch"));
            }
            if actual == *key {
                if found.is_some() {
                    return Err(err("duplicate verified singleton"));
                }
                found = Some(h);
            }
        }
        if seen == 0 || fp != upper {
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
        for (bits, partitions, external) in [
            (0, 64, false),
            (8, 256, false),
            (48, 1024, false),
            (64, 1, false),
            #[cfg(feature = "persistent")]
            (128, 64, false),
            #[cfg(feature = "persistent")]
            (128, 1, true),
            (0, 1, true),
            (48, 1, true),
        ] {
            let mut records = Records(BTreeMap::new());
            let build = if external {
                build_disk_hybrid_external
            } else {
                build_disk_hybrid_with_options
            };
            let stats = build(
                id,
                source.games.values().cloned(),
                &std::env::temp_dir(),
                BuildLimits {
                    max_scratch_bytes: 1024 * 1024,
                    max_partition_records: if external { 16 } else { 2000 },
                },
                DiskBuildOptions {
                    partitions,
                    fingerprint_bits: bits,
                    singleton_page_entries: 128,
                },
                &c,
                |k: &[u8], v: &[u8]| {
                    assert!(records.0.insert(k.to_vec(), v.to_vec()).is_none());
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(stats.singletons, 385);
            if external {
                assert_eq!(stats.scratch.merge_partitions, 1);
                assert!(stats.scratch.merge_passes >= 2);
                assert_eq!(stats.scratch.peak_sort_records, 16);
            }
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
