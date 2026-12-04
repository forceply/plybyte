//! Indexed canonical fragment membership: only conservative rejection precedes replay.
use super::*;
use crate::advanced::{
    records::{CompiledMetadata, RecordScope, RecordSource},
    CompiledFragment, Diagnostics, FragmentPostings, Plan,
};
struct Execution<'a> {
    fragment: &'a CompiledFragment,
    filter: &'a Filter,
    plan: Plan,
    scoped: Option<(&'a dyn RecordSource, &'a CompiledMetadata)>,
    inverted: Option<&'a FragmentPostings>,
}
impl<R: DiskRead> DiskIndex<'_, R> {
    /// ID-ordered visitor with explicit execution-plan diagnostics. The selected
    /// numeric projection is snapshot-bound, and summaries cover all variations.
    pub fn visit_fragment(
        &self,
        source: &impl Source,
        fragment: &CompiledFragment,
        f: &Filter,
        plan: Plan,
        c: &Cancel,
        visitor: impl FnMut(GameId) -> Result<()>,
    ) -> Result<Diagnostics> {
        self.execute_fragment(
            source,
            Execution {
                fragment,
                filter: f,
                plan,
                scoped: None,
                inverted: None,
            },
            c,
            visitor,
        )
    }
    /// Canonical record eligibility and extended metadata facts supplied by the
    /// logical storage adapter. No guessed kind, name split or missing capability.
    pub fn visit_fragment_scoped(
        &self,
        source: &impl RecordSource,
        fragment: &CompiledFragment,
        predicates: (&Filter, &CompiledMetadata),
        plan: Plan,
        c: &Cancel,
        visitor: impl FnMut(GameId) -> Result<()>,
    ) -> Result<Diagnostics> {
        let (f, meta) = predicates;
        if meta.scope() == RecordScope::GuidingTexts {
            return Err(Error::Invalid(
                "guiding texts have no playable position".into(),
            ));
        }
        c.check()?;
        if source.id() != self.id {
            return Err(Error::Conflict);
        }
        source.validate_metadata(meta.criteria())?;
        self.execute_fragment(
            source,
            Execution {
                fragment,
                filter: f,
                plan,
                scoped: Some((source, meta)),
                inverted: None,
            },
            c,
            visitor,
        )
    }
    /// Transpose sealed per-game summaries into optional piece-square bitmap postings.
    /// The caller keeps the same pinned snapshot; no persisted format change.
    pub fn build_fragment_postings(&self, c: &Cancel) -> Result<FragmentPostings> {
        if self.metadata.is_none() {
            return Err(Error::Unsupported("fragment index requires reachability"));
        }
        let mut postings = FragmentPostings::new(self.id);
        self.read.scan(&[6], &[7], &mut |k, v| {
            c.check()?;
            if k.len() != 9 {
                return Err(err("reach key length"));
            }
            let r = reach::Reach::decode(v)?;
            let (ever, always) = r.fragment_planes();
            postings.observe(
                GameId(u64::from_be_bytes(k[1..].try_into().unwrap())),
                ever,
                always,
                c,
            )?;
            Ok(true)
        })?;
        Ok(postings)
    }
    pub fn visit_fragment_postings(
        &self,
        source: &impl Source,
        fragment: &CompiledFragment,
        f: &Filter,
        postings: &FragmentPostings,
        c: &Cancel,
        visitor: impl FnMut(GameId) -> Result<()>,
    ) -> Result<Diagnostics> {
        self.execute_fragment(
            source,
            Execution {
                fragment,
                filter: f,
                plan: Plan::Inverted,
                scoped: None,
                inverted: Some(postings),
            },
            c,
            visitor,
        )
    }
    fn execute_fragment(
        &self,
        source: &impl Source,
        execution: Execution<'_>,
        c: &Cancel,
        mut visitor: impl FnMut(GameId) -> Result<()>,
    ) -> Result<Diagnostics> {
        let Execution {
            fragment,
            filter: f,
            plan,
            scoped,
            inverted,
        } = execution;
        c.check()?;
        if source.id() != self.id {
            return Err(Error::Conflict);
        }
        if self.metadata.is_none() {
            return Err(Error::Unsupported("fragment index requires reachability"));
        }
        let selected = self.selected(f, c)?;
        let candidates = if let Some(postings) = inverted {
            if postings.snapshot() != self.id {
                return Err(Error::Conflict);
            }
            let mut candidates = postings.candidates(fragment, c)?;
            if let Some(s) = &selected {
                candidates &= s;
            }
            Some(candidates)
        } else {
            None
        };

        let mut sampled = 0u64;
        let mut possible = 0u64;
        let plan = match plan {
            Plan::Auto if selected.as_ref().is_some_and(|s| s.len() <= 4096) => Plan::MetadataFirst,
            Plan::Auto => {
                // Cheap first-block selectivity sample; only influences work,
                // never which memberships are accepted. Threshold is experimental.
                self.read.scan(&[6], &[7], &mut |k, v| {
                    c.check()?;
                    if k.len() != 9 {
                        return Err(err("reach key length"));
                    }
                    sampled += 1;
                    if reach::Reach::decode(v)?.fragment_possible(fragment) {
                        possible += 1;
                    }
                    Ok(sampled < 128)
                })?;
                if sampled > 0 && possible * 10 >= sampled * 9 {
                    Plan::Replay
                } else {
                    Plan::ReachScan
                }
            }
            Plan::MetadataFirst if selected.is_none() => {
                return Err(Error::Unsupported(
                    "metadata-first needs numeric projection predicate",
                ))
            }
            Plan::Inverted if candidates.is_none() => {
                return Err(Error::Unsupported(
                    "inverted plan requires bitmap projection",
                ))
            }
            p => p,
        };
        let mut d = Diagnostics {
            plan,
            sampled_summaries: sampled,
            sampled_possible: possible,
            ..Default::default()
        };
        let mut check = |id: GameId, summary: Option<&[u8]>| -> Result<()> {
            c.check()?;
            d.records += 1;
            if selected.as_ref().is_some_and(|s| !s.contains(id.0)) {
                return Ok(());
            }
            if selected.is_none() && *f != Filter::All {
                d.headers += 1;
                let h = source.header(id)?;
                if h.id != id {
                    return Err(err("source header ID mismatch"));
                }
                if !filter(&h, f) {
                    return Ok(());
                }
            }
            if plan != Plan::Replay && plan != Plan::Inverted {
                d.summaries += 1;
                let r = reach::Reach::decode(summary.ok_or_else(|| err("missing reach summary"))?)?;
                if !r.fragment_possible(fragment) {
                    return Ok(());
                }
            }
            if let Some((record_source, metadata)) = scoped {
                d.headers += 1;
                let facts = record_source.facts(id)?;
                if facts.header.id != id {
                    return Err(err("record facts ID mismatch"));
                }
                if !metadata.header_matches(&facts) {
                    return Ok(());
                }
            }
            d.bodies += 1;
            let g = source.game(id, c)?;
            if g.header.id != id {
                return Err(err("source ID mismatch"));
            }
            if fragment.matches(&g, c, &mut d.work)? {
                if let Some((_, metadata)) = scoped {
                    if !metadata.ending_matches(&g, c)? {
                        return Ok(());
                    }
                }
                visitor(id)?;
                d.matches += 1;
            }
            Ok(())
        };
        if plan == Plan::Inverted {
            for id in candidates.as_ref().unwrap().iter() {
                check(GameId(id), None)?;
            }
        } else if plan == Plan::MetadataFirst {
            for id in selected.as_ref().unwrap().iter() {
                let k = prefix(6, &id.to_be_bytes());
                let v = self
                    .read
                    .get(&k, 217)?
                    .ok_or_else(|| err("missing reach summary"))?;
                check(GameId(id), Some(&v))?;
            }
        } else {
            self.read.scan(&[6], &[7], &mut |k, v| {
                if k.len() != 9 {
                    return Err(err("reach key length"));
                }
                check(
                    GameId(u64::from_be_bytes(k[1..].try_into().unwrap())),
                    Some(v),
                )?;
                Ok(true)
            })?;
        }
        c.check()?;
        Ok(d)
    }
}
