//! Bounded ranked windows. Scan matching groups, retain only page_size+1 rows.
//! Stable keyset cursor; unknown values sort last, then GameId ascending.
use super::*;
type Rank = (bool, u32, GameId);
fn rank(h: &Header, sort: Sort) -> Rank {
    let value = match sort {
        Sort::Id => Some(0),
        Sort::YearAscending => h.date.year_opt().map(u32::from),
        Sort::YearDescending => h.date.year_opt().map(|v| u32::from(u16::MAX - v)),
        Sort::WhiteEloDescending => known_rating(h.white_elo).map(|v| u32::MAX - v),
    };
    (value.is_none(), value.unwrap_or(0), h.id)
}
type Groups<'a> = dyn FnMut(GameId, Vec<Hit>) -> Result<bool> + 'a;
impl<R: DiskRead> DiskIndex<'_, R> {
    pub(super) fn ranked_page(
        &self,
        source: &impl Source,
        q: &Query,
        req: &PageRequest,
        cancel: &Cancel,
        scan: impl FnOnce(&mut Groups<'_>) -> Result<()>,
    ) -> Result<Page> {
        cancel.check()?;
        if source.id() != self.id {
            return Err(Error::Conflict);
        }
        if req.limit == 0 {
            return Err(Error::Invalid("zero limit".into()));
        }
        let bind = serde_json::to_vec(q).map_err(|e| Error::Invalid(e.to_string()))?;
        let after = if let Some(c) = &req.after {
            if c.snapshot != self.id
                || c.opaque.len() != bind.len() + 14
                || c.opaque[0] != 7
                || c.opaque[1] > 1
                || c.opaque[14..] != bind
            {
                return Err(Error::StaleCursor);
            }
            Some((
                c.opaque[1] != 0,
                u32::from_le_bytes(c.opaque[2..6].try_into().unwrap()),
                GameId(u64_at(&c.opaque, 6)?),
            ))
        } else {
            None
        };
        let selected = self.selected(&q.filter, cancel)?;
        let mut valid = after.is_none();
        let mut total = 0u64;
        let mut best = BTreeMap::<Rank, Row>::new();
        let limit = req.limit as usize;
        scan(&mut |id, hits| {
            cancel.check()?;
            if selected.as_ref().is_some_and(|s| !s.contains(id.0)) {
                return Ok(true);
            }
            let header = source.header(id)?;
            if header.id != id {
                return Err(err("source header id mismatch"));
            }
            if selected.is_none() && !filter(&header, &q.filter) {
                return Ok(true);
            }
            total += 1;
            let r = rank(&header, q.sort);
            if after == Some(r) {
                valid = true;
                return Ok(true);
            }
            if after.is_some_and(|a| r < a) {
                return Ok(true);
            }
            if best.len() <= limit || best.last_key_value().is_some_and(|(k, _)| r < *k) {
                best.insert(r, Row { header, hits });
                if best.len() > limit.saturating_add(1) {
                    best.pop_last();
                }
            }
            Ok(true)
        })?;
        if !valid || (after.is_some() && best.is_empty()) {
            return Err(Error::StaleCursor);
        }
        let next = if best.len() > limit {
            best.pop_last();
            let ((missing, value, id), _) = best.last_key_value().unwrap();
            let mut opaque = vec![7, u8::from(*missing)];
            opaque.extend(value.to_le_bytes());
            opaque.extend(id.0.to_le_bytes());
            opaque.extend(bind);
            Some(Cursor {
                snapshot: self.id,
                opaque,
            })
        } else {
            None
        };
        cancel.check()?;
        Ok(Page {
            rows: best.into_values().collect(),
            next,
            exact_total: req.exact_total.then_some(total),
        })
    }
}
