//! In-memory immutable generation overlay. Durable publication belongs to P1.
use super::*;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub enum Change {
    Insert(Game),
    Replace(Game),
    Delete(GameId),
}
impl Change {
    fn id(&self) -> GameId {
        match self {
            Self::Insert(g) | Self::Replace(g) => g.header.id,
            Self::Delete(id) => *id,
        }
    }
}
#[derive(Clone)]
pub struct GenerationIndex {
    id: SnapshotId,
    segments: Vec<Arc<Index>>,
    // latest segment owner per changed game; None is a tombstone.
    latest: BTreeMap<GameId, Option<usize>>,
    live: BTreeSet<GameId>,
    high_water: Option<GameId>,
}
struct SegmentSource<'a, S> {
    source: &'a S,
    id: SnapshotId,
}
impl<S: Source> Source for SegmentSource<'_, S> {
    fn id(&self) -> SnapshotId {
        self.id
    }
    fn header(&self, id: GameId) -> Result<Header> {
        self.source.header(id)
    }
    // Segment lookup must use direct occurrences; fetching historical bodies from a new snapshot would be wrong.
    fn game(&self, _: GameId, _: &Cancel) -> Result<Game> {
        Err(Error::Unsupported("generation segment body read"))
    }
}
impl GenerationIndex {
    pub fn build(
        id: SnapshotId,
        games: impl IntoIterator<Item = Game>,
        cancel: &Cancel,
    ) -> Result<Self> {
        Self::build_with_high_water(id, games, None, cancel)
    }
    /// Supply the allocator's high-water mark when starting from an existing database with deletions.
    pub fn build_with_high_water(
        id: SnapshotId,
        games: impl IntoIterator<Item = Game>,
        allocated_high_water: Option<GameId>,
        cancel: &Cancel,
    ) -> Result<Self> {
        let base = Arc::new(Index::build(id, games, Mode::Adaptive, cancel)?);
        let live = base.ids.iter().copied().collect();
        let high_water = base.ids.last().copied().max(allocated_high_water);
        Ok(Self {
            id,
            segments: vec![base],
            latest: BTreeMap::new(),
            live,
            high_water,
        })
    }
    pub fn id(&self) -> SnapshotId {
        self.id
    }
    pub fn segment_count(&self) -> usize {
        self.segments.len()
    }
    /// Caller provides the committed change set for exactly the next generation. No mutation of older readers.
    pub fn apply(
        &self,
        id: SnapshotId,
        changes: impl IntoIterator<Item = Change>,
        cancel: &Cancel,
    ) -> Result<Self> {
        cancel.check()?;
        if id.source != self.id.source || self.id.generation.checked_add(1) != Some(id.generation) {
            return Err(Error::Conflict);
        }
        let mut next = self.clone();
        let mut replacements = Vec::new();
        let mut seen = BTreeSet::new();
        let segment = next.segments.len();
        // Insert ids can arrive in any order, but must exceed previously allocated high-water.
        for change in changes {
            cancel.check()?;
            let game = change.id();
            if !seen.insert(game) {
                return Err(Error::Invalid("duplicate change id".into()));
            }
            match change {
                Change::Insert(g) => {
                    if self.high_water.is_some_and(|h| game <= h) || !next.live.insert(game) {
                        return Err(Error::Conflict);
                    }
                    next.high_water = next.high_water.max(Some(game));
                    next.latest.insert(game, Some(segment));
                    replacements.push(g);
                }
                Change::Replace(g) => {
                    if !next.live.contains(&game) {
                        return Err(Error::NotFound);
                    }
                    next.latest.insert(game, Some(segment));
                    replacements.push(g);
                }
                Change::Delete(_) => {
                    if !next.live.remove(&game) {
                        return Err(Error::NotFound);
                    }
                    next.latest.insert(game, None);
                }
            }
        }
        next.segments.push(Arc::new(Index::build(
            id,
            replacements,
            Mode::Adaptive,
            cancel,
        )?));
        next.id = id;
        cancel.check()?;
        Ok(next)
    }
    fn check(&self, source: &impl Source, cancel: &Cancel) -> Result<()> {
        cancel.check()?;
        if source.id() != self.id {
            return Err(Error::Conflict);
        }
        Ok(())
    }
    pub fn query(&self, source: &impl Source, q: &Query, cancel: &Cancel) -> Result<Vec<Row>> {
        self.check(source, cancel)?;
        let hits = if let Some(pos) = &q.position {
            let mut hits = BTreeMap::new();
            for (i, segment) in self.segments.iter().enumerate() {
                let proxy = SegmentSource {
                    source,
                    id: segment.snapshot,
                };
                for (id, values) in segment.hits(&proxy, pos, cancel)? {
                    cancel.check()?;
                    if self.latest.get(&id).copied().unwrap_or(Some(0)) == Some(i) {
                        hits.insert(id, values);
                    }
                }
            }
            hits
        } else {
            self.live.iter().map(|&id| (id, vec![])).collect()
        };
        let mut rows = Vec::new();
        for (id, hits) in hits {
            cancel.check()?;
            let header = source.header(id)?;
            if filter(&header, &q.filter) {
                rows.push(Row { header, hits });
            }
        }
        sort_rows(&mut rows, q.sort);
        cancel.check()?;
        Ok(rows)
    }
    pub fn aggregate(&self, source: &impl Source, q: &Query, cancel: &Cancel) -> Result<Stats> {
        let mut stats = Stats::new();
        for row in self.query(source, q, cancel)? {
            for h in row.hits {
                cancel.check()?;
                accumulate(&mut stats, h.next, &row.header);
            }
        }
        Ok(stats)
    }
    /// Build a replacement base from exactly the same immutable source; keep high-water after deletions.
    pub fn compact(&self, source: &impl Source, cancel: &Cancel) -> Result<Self> {
        self.check(source, cancel)?;
        let mut games = Vec::with_capacity(self.live.len());
        for &id in &self.live {
            cancel.check()?;
            let g = source.game(id, cancel)?;
            if g.header.id != id {
                return Err(Error::Corrupt("source id mismatch".into()));
            }
            games.push(g);
        }
        let mut next = Self::build(self.id, games, cancel)?;
        next.high_water = self.high_water;
        Ok(next)
    }
}
