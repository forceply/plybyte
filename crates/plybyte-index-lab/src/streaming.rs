//! Bounded exact-position page and aggregation path; packed blocks carry seek checkpoints.
use super::*;

const STRIDE: usize = 128;
#[derive(Debug)]
struct Checkpoint {
    first: GameId,
    prev: u64,
    offset: usize,
}
#[derive(Debug)]
pub(super) struct Packed {
    pub(super) bytes: Vec<u8>,
    skips: Vec<Checkpoint>,
    counts: [u64; 2],
}
impl Packed {
    pub(super) fn new(hits: &[Hit]) -> Self {
        let mut bytes = Vec::new();
        let mut skips = Vec::new();
        let mut prev = 0;
        let mut last = None;
        let mut last_main = None;
        let mut counts = [0, 0];
        for h in hits {
            if last != Some(h.game) {
                if counts[1] % STRIDE as u64 == 0 {
                    skips.push(Checkpoint {
                        first: h.game,
                        prev,
                        offset: bytes.len(),
                    });
                }
                counts[1] += 1;
                last = Some(h.game);
            }
            if h.variation.is_empty() && last_main != Some(h.game) {
                counts[0] += 1;
                last_main = Some(h.game);
            }
            put(h.game.0 - prev, &mut bytes);
            prev = h.game.0;
            put(h.ply.into(), &mut bytes);
            put(h.variation.len() as u64, &mut bytes);
            for &v in &h.variation {
                put(v.into(), &mut bytes);
            }
            put(h.next.map_or(0, |v| u64::from(v) + 1), &mut bytes);
        }
        Self {
            bytes,
            skips,
            counts,
        }
    }
    pub(super) fn checkpoint_bytes(&self) -> usize {
        self.skips.len() * 24 + 16
    }
    fn iter_from(&self, from: Option<GameId>) -> Decoder<'_> {
        let c = from
            .and_then(|id| self.skips.partition_point(|c| c.first <= id).checked_sub(1))
            .map(|i| &self.skips[i]);
        Decoder {
            bytes: &self.bytes,
            at: c.map_or(0, |c| c.offset),
            id: c.map_or(0, |c| c.prev),
        }
    }
}
struct Decoder<'a> {
    bytes: &'a [u8],
    at: usize,
    id: u64,
}
impl Decoder<'_> {
    fn next(&mut self) -> Result<Option<Hit>> {
        if self.at == self.bytes.len() {
            return Ok(None);
        }
        let read = |at: &mut usize| get(self.bytes, at);
        self.id = self
            .id
            .checked_add(read(&mut self.at)?)
            .ok_or_else(|| Error::Corrupt("id overflow".into()))?;
        let ply = u32::try_from(read(&mut self.at)?)
            .map_err(|_| Error::Corrupt("ply overflow".into()))?;
        let len = read(&mut self.at)?;
        if len > 256 || len % 2 != 0 {
            return Err(Error::Corrupt("path length".into()));
        }
        let mut variation = Vec::new();
        for _ in 0..len {
            variation.push(
                u32::try_from(read(&mut self.at)?)
                    .map_err(|_| Error::Corrupt("path overflow".into()))?,
            );
        }
        let m = read(&mut self.at)?;
        let next = if m == 0 {
            None
        } else {
            Some(u16::try_from(m - 1).map_err(|_| Error::Corrupt("move overflow".into()))?)
        };
        Ok(Some(Hit {
            game: GameId(self.id),
            variation,
            ply,
            next,
        }))
    }
}
impl Posting {
    fn direct(&self) -> bool {
        matches!(self, Self::Direct(_) | Self::Single(_) | Self::Packed(_))
    }
    fn count_hint(&self, scope: Scope) -> Option<u64> {
        match self {
            Self::Packed(p) => Some(p.counts[usize::from(scope == Scope::AllVariations)]),
            Self::Single(h) => Some(u64::from(
                scope == Scope::AllVariations || h.variation.is_empty(),
            )),
            _ => None,
        }
    }
    /// Stop on visitor false. At most one game's matching hits buffered.
    pub(super) fn groups(
        &self,
        from: Option<GameId>,
        q: &PositionQuery,
        cancel: &Cancel,
        mut visit: impl FnMut(GameId, Vec<Hit>) -> Result<bool>,
    ) -> Result<()> {
        let mut current = None;
        let mut hits = Vec::new();
        let mut accept = |h: Hit| -> Result<bool> {
            cancel.check()?;
            if from.is_some_and(|id| h.game < id) {
                return Ok(true);
            }
            if current != Some(h.game) {
                if let Some(id) = current {
                    if !hits.is_empty() && !visit(id, std::mem::take(&mut hits))? {
                        return Ok(false);
                    }
                }
                current = Some(h.game);
            }
            if (q.scope == Scope::AllVariations || h.variation.is_empty())
                && (q.occurrences == Occurrences::All || hits.is_empty())
            {
                hits.push(h);
            }
            Ok(true)
        };
        match self {
            Self::Single(h) => {
                if !accept(h.clone())? {
                    return cancel.check();
                }
            }
            Self::Direct(v) => {
                let start = from.map_or(0, |id| v.partition_point(|h| h.game < id));
                for h in &v[start..] {
                    if !accept(h.clone())? {
                        return cancel.check();
                    }
                }
            }
            Self::Packed(p) => {
                let mut iter = p.iter_from(from);
                while let Some(h) = iter.next()? {
                    if !accept(h)? {
                        return cancel.check();
                    }
                }
            }
            _ => return Err(Error::Unsupported("direct occurrence groups")),
        }
        if let Some(id) = current {
            if !hits.is_empty() {
                visit(id, hits)?;
            }
        }
        cancel.check()
    }
}
impl Index {
    pub(super) fn streaming_page(
        &self,
        source: &impl Source,
        q: &Query,
        p: &PageRequest,
        cancel: &Cancel,
    ) -> Result<Option<Page>> {
        self.check(source, cancel)?;
        if q.sort != Sort::Id {
            return Ok(None);
        }
        let Some(pos) = &q.position else {
            return Ok(None);
        };
        let Position::Exact(start) = &pos.position else {
            return Ok(None);
        };
        let key = Key::of(&start.board()?);
        let posting = self.lookup(source, &key, cancel)?;
        if posting.as_ref().is_some_and(|p| !p.direct()) {
            return Ok(None);
        }
        let binding = serde_json::to_vec(q).map_err(|e| Error::Invalid(e.to_string()))?;
        let after = if let Some(c) = &p.after {
            if c.snapshot != self.snapshot
                || c.opaque.len() != binding.len() + 9
                || c.opaque[0] != 1
                || c.opaque[9..] != binding
            {
                return Err(Error::StaleCursor);
            }
            Some(GameId(u64::from_le_bytes(
                c.opaque[1..9].try_into().unwrap(),
            )))
        } else {
            None
        };
        let Some(posting) = posting else {
            if after.is_some() {
                return Err(Error::StaleCursor);
            }
            return Ok(Some(Page {
                rows: vec![],
                next: None,
                exact_total: p.exact_total.then_some(0),
            }));
        };
        let selected = self.select_metadata(&q.filter, cancel)?;
        let hint = if q.filter == Filter::All {
            posting.count_hint(pos.scope)
        } else {
            selected.as_ref().and_then(|s| {
                self.hot
                    .get(&key)
                    .map(|v| v[usize::from(pos.scope == Scope::AllVariations)].intersection_len(s))
            })
        };
        let count_scan = p.exact_total && hint.is_none();
        let from = if count_scan { None } else { after };
        let mut total = 0u64;
        let mut valid = after.is_none();
        let mut more = false;
        let mut rows = Vec::new();
        posting.groups(from, pos, cancel, |id, hits| {
            // For an unfiltered exact count, only membership matters, not header materialization.
            let need_row = after.is_none_or(|a| id > a) && rows.len() < p.limit as usize;
            if selected.as_ref().is_some_and(|s| !s.contains(id.0)) {
                return Ok(true);
            }
            let fallback = q.filter != Filter::All && selected.is_none();
            let header = if fallback || need_row {
                Some(source.header(id)?)
            } else {
                None
            };
            if fallback && !filter(header.as_ref().unwrap(), &q.filter) {
                return Ok(true);
            }
            total += 1;
            if after == Some(id) {
                valid = true;
                return Ok(true);
            }
            if after.is_some_and(|a| id < a) {
                return Ok(true);
            }
            if need_row {
                rows.push(Row {
                    header: header.unwrap(),
                    hits,
                });
            } else {
                more = true;
                if !count_scan {
                    return Ok(false);
                }
            }
            Ok(true)
        })?;
        if !valid || (after.is_some() && rows.is_empty()) {
            return Err(Error::StaleCursor);
        }
        let next = if more {
            let mut opaque = vec![1];
            opaque.extend(rows.last().unwrap().header.id.0.to_le_bytes());
            opaque.extend(binding);
            Some(Cursor {
                snapshot: self.snapshot,
                opaque,
            })
        } else {
            None
        };
        Ok(Some(Page {
            rows,
            next,
            exact_total: p.exact_total.then_some(hint.unwrap_or(total)),
        }))
    }
    pub(super) fn streaming_query(
        &self,
        source: &impl Source,
        q: &Query,
        cancel: &Cancel,
    ) -> Result<Option<Vec<Row>>> {
        let Some(pos) = &q.position else {
            return Ok(None);
        };
        let Position::Exact(start) = &pos.position else {
            return Ok(None);
        };
        let Some(posting) = self.lookup(source, &Key::of(&start.board()?), cancel)? else {
            return Ok(Some(vec![]));
        };
        if !posting.direct() {
            return Ok(None);
        }
        let selected = self.select_metadata(&q.filter, cancel)?;
        let mut rows = Vec::new();
        posting.groups(None, pos, cancel, |id, hits| {
            if selected.as_ref().is_some_and(|s| !s.contains(id.0)) {
                return Ok(true);
            }
            let header = source.header(id)?;
            if selected.is_some() || filter(&header, &q.filter) {
                rows.push(Row { header, hits });
            }
            Ok(true)
        })?;
        if q.sort != Sort::Id {
            sort_rows(&mut rows, q.sort);
        }
        cancel.check()?;
        Ok(Some(rows))
    }
    pub(super) fn streaming_aggregate(
        &self,
        source: &impl Source,
        q: &Query,
        cancel: &Cancel,
    ) -> Result<Option<Stats>> {
        let Some(pos) = &q.position else {
            return Ok(None);
        };
        let Position::Exact(start) = &pos.position else {
            return Ok(None);
        };
        let Some(posting) = self.lookup(source, &Key::of(&start.board()?), cancel)? else {
            return Ok(Some(Stats::new()));
        };
        if !posting.direct() {
            return Ok(None);
        }
        let mut stats = Stats::new();
        let selected = self.select_metadata(&q.filter, cancel)?;
        posting.groups(None, pos, cancel, |id, hits| {
            if selected.as_ref().is_some_and(|s| !s.contains(id.0)) {
                return Ok(true);
            }
            if let Some(meta) = &self.metadata {
                if q.filter == Filter::All || selected.is_some() {
                    let m = meta.get(id)?;
                    for h in hits {
                        cancel.check()?;
                        accumulate_numeric(&mut stats, h.next, m.result, m.ratings);
                    }
                    return Ok(true);
                }
            }
            let header = source.header(id)?;
            if filter(&header, &q.filter) {
                for h in hits {
                    cancel.check()?;
                    accumulate(&mut stats, h.next, &header);
                }
            }
            Ok(true)
        })?;
        Ok(Some(stats))
    }
}
