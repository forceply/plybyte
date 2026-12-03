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
        scope: Scope,
        occ: Occurrences,
        cancel: &Cancel,
        mut visit: impl FnMut(GameId, Vec<Hit>) -> Result<bool>,
    ) -> Result<()> {
        self.check_pattern(source, p, cancel)?;
        self.read.scan(&[6], &[7], &mut |k, v| {
            cancel.check()?;
            if k.len() != 9 {
                return Err(err("reach key length"));
            }
            if !reach::Reach::decode(v)?.possible(p) {
                return Ok(true);
            }
            let id = GameId(u64::from_be_bytes(k[1..].try_into().unwrap()));
            let g = source.game(id, cancel)?;
            if g.header.id != id {
                return Err(err("source id mismatch"));
            }
            let mut hits = vec![];
            walk(&g, scope, cancel, |k, h| {
                if p.matches(&k) && (occ == Occurrences::All || hits.is_empty()) {
                    hits.push(h);
                }
                Ok(())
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
        self.visit_pattern(source, p, scope, occ, cancel, |id, hits| {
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
        self.visit_pattern(source, p, pos.scope, pos.occurrences, cancel, |id, hits| {
            let h = source.header(id)?;
            if filter(&h, &q.filter) {
                rows.push(Row { header: h, hits });
            }
            Ok(true)
        })?;
        sort_rows(&mut rows, q.sort);
        cancel.check()?;
        Ok(rows)
    }
    pub(super) fn partial_page(
        &self,
        source: &impl Source,
        q: &Query,
        p: &Pattern,
        req: &PageRequest,
        cancel: &Cancel,
    ) -> Result<Page> {
        let pos = q.position.as_ref().unwrap();
        self.ranked_page(source, q, req, cancel, |visit| {
            self.visit_pattern(source, p, pos.scope, pos.occurrences, cancel, visit)
        })
    }
}
