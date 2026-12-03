//! Persistent reachability summaries with exact replay of retained candidates.
use super::*;
pub(super) fn from_query(q: &Query) -> Option<Pattern> {
    match &q.position.as_ref()?.position {
        Position::Partial { masks, turn } => Some(Pattern {
            masks: masks.clone(),
            turn: *turn,
            ..Pattern::default()
        }),
        _ => None,
    }
}
impl<R: DiskRead> DiskIndex<'_, R> {
    fn check_pattern(&self, source: &impl Source, p: &Pattern, cancel: &Cancel) -> Result<()> {
        cancel.check()?;
        if source.id() != self.id {
            return Err(Error::Conflict);
        }
        if self.metadata.is_none() {
            return Err(Error::Unsupported("disk reachability not built"));
        }
        p.validate()
    }
    pub fn pattern_candidates(
        &self,
        source: &impl Source,
        p: &Pattern,
        cancel: &Cancel,
    ) -> Result<Vec<GameId>> {
        self.check_pattern(source, p, cancel)?;
        let mut out = vec![];
        self.read.scan(&[6], &[7], &mut |k, v| {
            cancel.check()?;
            if k.len() != 9 {
                return Err(err("reach key length"));
            }
            let id = GameId(u64::from_be_bytes(k[1..].try_into().unwrap()));
            if reach::Reach::decode(v)?.possible(p) {
                out.push(id);
            }
            Ok(true)
        })?;
        Ok(out)
    }
    fn visit_pattern(
        &self,
        source: &impl Source,
        p: &Pattern,
        traversal: (Scope, Occurrences),
        selection: (Option<GameId>, Option<&roaring::RoaringTreemap>),
        cancel: &Cancel,
        mut visit: impl FnMut(GameId, Vec<Hit>) -> Result<bool>,
    ) -> Result<()> {
        self.check_pattern(source, p, cancel)?;
        let (scope, occ) = traversal;
        let (from, allowed) = selection;
        let lower = from.map_or_else(|| vec![6], |id| prefix(6, &id.0.to_be_bytes()));
        self.read.scan(&lower, &[7], &mut |k, v| {
            cancel.check()?;
            if k.len() != 9 {
                return Err(err("reach key length"));
            }
            let id = GameId(u64::from_be_bytes(k[1..].try_into().unwrap()));
            if allowed.is_some_and(|a| !a.contains(id.0)) {
                return Ok(true);
            }
            if !reach::Reach::decode(v)?.possible(p) {
                return Ok(true);
            }
            let g = source.game(id, cancel)?;
            if g.header.id != id {
                return Err(err("source id mismatch"));
            }
            let mut hits = vec![];
            walk_until(&g, scope, cancel, |k, h| {
                if p.matches(&k) {
                    hits.push(h);
                    return Ok(occ == Occurrences::All);
                }
                Ok(true)
            })?;
            if hits.is_empty() {
                Ok(true)
            } else {
                visit(id, hits)
            }
        })?;
        cancel.check()
    }
    pub fn pattern_hits(
        &self,
        source: &impl Source,
        p: &Pattern,
        scope: Scope,
        occ: Occurrences,
        cancel: &Cancel,
    ) -> Result<BTreeMap<GameId, Vec<Hit>>> {
        let mut out = BTreeMap::new();
        self.visit_pattern(source, p, (scope, occ), (None, None), cancel, |id, hits| {
            out.insert(id, hits);
            Ok(true)
        })?;
        Ok(out)
    }
    pub(super) fn partial_query(
        &self,
        source: &impl Source,
        q: &Query,
        p: &Pattern,
        cancel: &Cancel,
    ) -> Result<Vec<Row>> {
        let pos = q.position.as_ref().unwrap();
        let mut rows = vec![];
        let selected = self.selected(&q.filter, cancel)?;
        self.visit_pattern(
            source,
            p,
            (pos.scope, pos.occurrences),
            (None, selected.as_ref()),
            cancel,
            |id, hits| {
                let h = source.header(id)?;
                if h.id != id {
                    return Err(err("source header id mismatch"));
                }
                if selected.is_some() || filter(&h, &q.filter) {
                    rows.push(Row { header: h, hits });
                }
                Ok(true)
            },
        )?;
        sort_rows(&mut rows, q.sort);
        cancel.check()?;
        Ok(rows)
    }
    pub(super) fn partial_aggregate(
        &self,
        source: &impl Source,
        q: &Query,
        p: &Pattern,
        cancel: &Cancel,
    ) -> Result<Stats> {
        let pos = q.position.as_ref().unwrap();
        let selected = self.selected(&q.filter, cancel)?;
        let mut stats = Stats::new();
        self.visit_pattern(
            source,
            p,
            (pos.scope, pos.occurrences),
            (None, selected.as_ref()),
            cancel,
            |id, hits| {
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
                let h = source.header(id)?;
                if h.id != id {
                    return Err(err("source header id mismatch"));
                }
                if filter(&h, &q.filter) {
                    for hit in hits {
                        cancel.check()?;
                        accumulate(&mut stats, hit.next, &h);
                    }
                }
                Ok(true)
            },
        )?;
        Ok(stats)
    }
    pub(super) fn partial_page(
        &self,
        source: &impl Source,
        q: &Query,
        p: &Pattern,
        req: &PageRequest,
        cancel: &Cancel,
    ) -> Result<Page> {
        self.check_pattern(source, p, cancel)?;
        let pos = q.position.as_ref().unwrap();
        let selected = self.selected(&q.filter, cancel)?;
        if q.sort != Sort::Id {
            return self.ranked_page(source, q, req, cancel, |visit| {
                self.visit_pattern(
                    source,
                    p,
                    (pos.scope, pos.occurrences),
                    (None, selected.as_ref()),
                    cancel,
                    visit,
                )
            });
        }
        if req.limit == 0 {
            return Err(Error::Invalid("zero limit".into()));
        }
        let bind = serde_json::to_vec(q).map_err(|e| Error::Invalid(e.to_string()))?;
        let after = if let Some(c) = &req.after {
            if c.snapshot != self.id
                || c.opaque.len() != bind.len() + 9
                || c.opaque[0] != 6
                || c.opaque[9..] != bind
            {
                return Err(Error::StaleCursor);
            }
            Some(GameId(u64_at(&c.opaque, 1)?))
        } else {
            None
        };
        let mut valid = after.is_none();
        let mut total = 0u64;
        let mut more = false;
        let mut rows = vec![];
        let from = if req.exact_total { None } else { after };
        self.visit_pattern(
            source,
            p,
            (pos.scope, pos.occurrences),
            (from, selected.as_ref()),
            cancel,
            |id, hits| {
                let need = after.is_none_or(|a| id > a) && rows.len() < req.limit as usize;
                let fallback = q.filter != Filter::All && selected.is_none();
                let h = if need || fallback {
                    let h = source.header(id)?;
                    if h.id != id {
                        return Err(err("source header id mismatch"));
                    }
                    Some(h)
                } else {
                    None
                };
                if fallback && !filter(h.as_ref().unwrap(), &q.filter) {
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
                if need {
                    rows.push(Row {
                        header: h.unwrap(),
                        hits,
                    });
                } else {
                    more = true;
                    if !req.exact_total {
                        return Ok(false);
                    }
                }
                Ok(true)
            },
        )?;
        if !valid || (after.is_some() && rows.is_empty()) {
            return Err(Error::StaleCursor);
        }
        let next = if more {
            let mut opaque = vec![6];
            opaque.extend(rows.last().unwrap().header.id.0.to_le_bytes());
            opaque.extend(bind);
            Some(Cursor {
                snapshot: self.id,
                opaque,
            })
        } else {
            None
        };
        Ok(Page {
            rows,
            next,
            exact_total: req.exact_total.then_some(total),
        })
    }
}
