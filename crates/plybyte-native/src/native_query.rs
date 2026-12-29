//! Native physical execution for proven exact cases. All other requests
//! remain on the canonical replay/evaluation path. No public query API fork.
use super::*;
use chessdb::query as q;
use std::collections::BTreeSet;
use std::ops::Bound;

// Optional metadata is bound to the exact generation. Old files and files
// changed by older writers cannot accidentally use stale proof/counters.
const DOMAIN_KEY: &[u8] = b"canonical-native-domain-v1";
const GAMES: u8 = 1;
const STANDARD: u8 = 2; // standard start and every mainline move label <= u16::MAX
const ROOT_STATS: u8 = 8; // exact standard-start opening aggregates
const FOLDED: u8 = 4; // complete canonical folded secondary namespace
#[derive(Clone, Copy, Default)]
pub(super) struct NativeDomain(u8);
impl NativeDomain {
    pub(super) fn empty() -> Self {
        Self(GAMES | STANDARD | FOLDED | ROOT_STATS)
    }
    pub(super) fn get(tables: Tables, tx: &RoTxn, sid: Snapshot) -> Result<Self> {
        let Some(b) = tables.meta.get(tx, DOMAIN_KEY).map_err(io)? else {
            return Ok(Self::default());
        };
        if b.len() != 9 || b[8] & !15 != 0 {
            return Err(bad("native query domain marker"));
        }
        if u64::from_le_bytes(b[..8].try_into().unwrap()) != sid.generation {
            return Ok(Self::default());
        }
        Ok(Self(b[8]))
    }
    pub(super) fn put(self, tables: Tables, tx: &mut RwTxn, sid: Snapshot) -> Result<()> {
        let mut b = [0; 9];
        b[..8].copy_from_slice(&sid.generation.to_le_bytes());
        b[8] = self.0;
        tables.meta.put(tx, DOMAIN_KEY, &b).map_err(io)
    }
    pub(super) fn observe(&mut self, g: &Game, kind: RecordKind) {
        if kind != RecordKind::Game {
            self.0 &= !(GAMES | ROOT_STATS);
        }
        if g.start != Start::Standard || g.header.mainline_plies > 131070 {
            self.0 &= !(STANDARD | ROOT_STATS);
        }
    }
    pub(super) fn folded(self) -> bool {
        self.0 & FOLDED != 0
    }
    pub(super) fn begin_rescan(&mut self) {
        self.0 |= GAMES | STANDARD;
    }
    pub(super) fn all_games(self) -> bool {
        self.0 & GAMES != 0
    }
    pub(super) fn standard(self) -> bool {
        self.0 & STANDARD != 0
    }
    #[cfg(any(test, feature = "research"))]
    pub(super) fn certify_folded(&mut self) {
        self.0 |= FOLDED;
    }
    pub(super) fn validate(self, g: &Game, kind: RecordKind) -> Result<()> {
        let mut check = self;
        check.observe(g, kind);
        if check.0 != self.0 {
            return Err(bad("native query domain proof contradicted"));
        }
        Ok(())
    }
}
// Standard-start root is a single, ubiquitous exact opening position.
// Its first continuation and complete ChessDB statistics can be maintained
// in the same transaction as the game. Unsupported facts disable the cache
// instead of changing the observable error behavior of the explorer.
const ROOT_PREFIX: &[u8] = b"canonical-root-statistics-v1/";
type Counters = [u64; 11];

fn counters(s: &q::ExplorerStats) -> Counters {
    [
        s.count,
        s.white_wins,
        s.black_wins,
        s.draws,
        s.both_lost,
        s.unfinished,
        s.unscored,
        s.rating_sum[0],
        s.rating_sum[1],
        s.rating_count[0],
        s.rating_count[1],
    ]
}
fn stats(v: Counters) -> q::ExplorerStats {
    q::ExplorerStats {
        count: v[0],
        white_wins: v[1],
        black_wins: v[2],
        draws: v[3],
        both_lost: v[4],
        unfinished: v[5],
        unscored: v[6],
        rating_sum: [v[7], v[8]],
        rating_count: [v[9], v[10]],
    }
}
fn decode_counters(bytes: &[u8]) -> Result<Counters> {
    if bytes.len() != 88 {
        return Err(bad("native root aggregate length"));
    }
    let mut v = [0; 11];
    for (slot, chunk) in v.iter_mut().zip(bytes.chunks_exact(8)) {
        *slot = u64::from_le_bytes(chunk.try_into().map_err(bad)?);
    }
    if v[0] == 0
        || v[1..7].iter().try_fold(0u64, |a, b| a.checked_add(*b)) != Some(v[0])
        || v[9] > v[0]
        || v[10] > v[0]
    {
        return Err(bad("native root aggregate invariant"));
    }
    Ok(v)
}
fn root_contribution(g: &Game, attrs: Option<&StoredAttributes>) -> Option<(u32, Counters)> {
    let next = g.line.moves.first().map_or(0, |n| u32::from(n.word) + 1);
    let mut s = q::ExplorerStats::default();
    s.observe(&SharedHeader::Full(g.header.clone(), attrs.cloned()))
        .ok()?;
    Some((next, counters(&s)))
}
fn root_delta(v: &mut Counters, change: Counters, add: bool) -> Result<()> {
    for (slot, delta) in v.iter_mut().zip(change) {
        *slot = if add {
            slot.checked_add(delta)
        } else {
            slot.checked_sub(delta)
        }
        .ok_or_else(|| bad("native root aggregate delta"))?;
    }
    Ok(())
}
impl NativeDomain {
    pub(super) fn root_stats(self) -> bool {
        self.0 & (ROOT_STATS | GAMES | STANDARD) == ROOT_STATS | GAMES | STANDARD
    }
    pub(super) fn update_root(
        &mut self,
        tables: Tables,
        t: &mut RwTxn,
        old: Option<(&Game, Option<&StoredAttributes>)>,
        new: Option<(&Game, Option<&StoredAttributes>)>,
    ) -> Result<()> {
        if !self.root_stats() {
            return Ok(());
        }
        let a = old.and_then(|(g, attrs)| root_contribution(g, attrs));
        let b = new.and_then(|(g, attrs)| root_contribution(g, attrs));
        if old.is_some() != a.is_some() || new.is_some() != b.is_some() {
            self.0 &= !ROOT_STATS;
            return Ok(());
        }
        if a == b {
            return Ok(());
        }
        for ((word, change), add) in a
            .into_iter()
            .map(|v| (v, false))
            .chain(b.into_iter().map(|v| (v, true)))
        {
            let mut k = ROOT_PREFIX.to_vec();
            k.extend(word.to_be_bytes());
            let mut v = tables
                .meta
                .get(t, &k)
                .map_err(io)?
                .map(decode_counters)
                .transpose()?
                .unwrap_or([0; 11]);
            root_delta(&mut v, change, add)?;
            if v[0] == 0 {
                if v != [0; 11] || !tables.meta.delete(t, &k).map_err(io)? {
                    return Err(bad("native root aggregate removal"));
                }
            } else {
                let mut bytes = [0; 88];
                for (chunk, n) in bytes.chunks_exact_mut(8).zip(v) {
                    chunk.copy_from_slice(&n.to_le_bytes());
                }
                tables.meta.put(t, &k, &bytes).map_err(io)?;
            }
        }
        Ok(())
    }
    pub(super) fn verify_root(
        self,
        tables: Tables,
        t: &RoTxn,
        games: &BTreeMap<u32, Counters>,
        c: &Cancel,
    ) -> Result<()> {
        if self.root_stats() && read_root(tables, t, c)? != *games {
            return Err(bad("native root aggregate semantic mismatch"));
        }
        Ok(())
    }
}
pub(super) fn verify_root_game(
    games: &mut BTreeMap<u32, Counters>,
    g: &Game,
    attrs: Option<&StoredAttributes>,
) -> Result<()> {
    let (word, v) =
        root_contribution(g, attrs).ok_or_else(|| bad("native root aggregate fact proof"))?;
    root_delta(games.entry(word).or_default(), v, true)
}
fn read_root(tables: Tables, t: &RoTxn, c: &Cancel) -> Result<BTreeMap<u32, Counters>> {
    let mut out = BTreeMap::new();
    for row in tables.meta.prefix_iter(t, ROOT_PREFIX).map_err(io)? {
        c.check()?;
        let (k, v) = row.map_err(io)?;
        let word = u32::from_be_bytes(k[ROOT_PREFIX.len()..].try_into().map_err(bad)?);
        if word > u32::from(u16::MAX) + 1 {
            return Err(bad("native root aggregate word"));
        }
        out.insert(word, decode_counters(v)?);
    }
    Ok(out)
}
impl Pinned<'_> {
    pub(crate) fn try_native_root_statistics(
        &self,
        query: &q::Query,
        target: &q::ExactPosition,
        c: &Cancel,
    ) -> Result<Option<q::OpeningStatistics>> {
        c.check()?;
        if query.sort() != q::Sort::Id
            || query.eligibility() != q::Eligibility::Games
            || query.projection() != q::Projection::Ids
            || !matches!(query.expression(), q::Expr::True)
            || !target.holds(&gigachess::Board::startpos())
            || !self.native_domain()?.root_stats()
        {
            return Ok(None);
        }
        let req = q::PageRequest::new(1).map_err(shared_query_error)?;
        let _validator = chessdb_exec::query::ExplorerCollector::new_mode(
            self.sid,
            query,
            target,
            &req,
            &NativeQueryCapabilities::page(),
            chessdb_exec::query::ExplorerOutput::Statistics,
        )
        .map_err(shared_query_error)?;
        let mut total = 0u64;
        let mut continuations = BTreeMap::new();
        for (word, v) in read_root(self.tables, self.tx, c)? {
            total = total
                .checked_add(v[0])
                .ok_or_else(|| bad("native root aggregate total"))?;
            let next = if word == 0 {
                None
            } else {
                Some((word - 1) as u16)
            };
            continuations.insert(next, stats(v));
        }
        if total != self.count()? {
            return Err(bad("native root aggregate membership"));
        }
        Ok(Some(q::OpeningStatistics {
            snapshot: self.sid,
            selection: query.clone(),
            target: target.clone(),
            continuations,
            total,
        }))
    }
}
fn read_count(bytes: &[u8]) -> Result<u64> {
    let n = u64::from_le_bytes(bytes.try_into().map_err(bad)?);
    if n == 0 {
        return Err(bad("zero folded posting count"));
    }
    Ok(n)
}
pub(super) fn update_folded(
    tables: Tables,
    t: &mut RwTxn,
    digest: &mut [u8; 32],
    old: Option<&Game>,
    new: Option<&Game>,
) -> Result<()> {
    let a = crate::metadata_index::folded_keys(old);
    let b = crate::metadata_index::folded_keys(new);
    for (posting, add) in a
        .difference(&b)
        .map(|p| (p, false))
        .chain(b.difference(&a).map(|p| (p, true)))
    {
        let ck = crate::metadata_index::folded_count_key(posting);
        let prev = tables
            .secondary
            .get(t, &ck)
            .map_err(io)?
            .map(read_count)
            .transpose()?
            .unwrap_or(0);
        let n = if add {
            if tables.secondary.get(t, posting).map_err(io)?.is_some() {
                return Err(bad("duplicate folded posting"));
            }
            tables.secondary.put(t, posting, b"").map_err(io)?;
            prev.checked_add(1)
        } else {
            if !tables.secondary.delete(t, posting).map_err(io)? {
                return Err(bad("missing folded posting"));
            }
            prev.checked_sub(1)
        }
        .ok_or_else(|| bad("folded count delta"))?;
        xor_record(digest, 2, posting, b"");
        if prev > 0 {
            xor_record(digest, 2, &ck, &prev.to_le_bytes());
        }
        if n > 0 {
            tables.secondary.put(t, &ck, &n.to_le_bytes()).map_err(io)?;
            xor_record(digest, 2, &ck, &n.to_le_bytes());
        } else if !tables.secondary.delete(t, &ck).map_err(io)? {
            return Err(bad("missing folded count"));
        }
    }
    Ok(())
}

impl Pinned<'_> {
    fn native_domain(&self) -> Result<NativeDomain> {
        if let Some(&domain) = self.native_domain_cache.get() {
            return Ok(domain);
        }
        let domain = NativeDomain::get(self.tables, self.tx, self.sid)?;
        let _ = self.native_domain_cache.set(domain);
        Ok(domain)
    }

    // Shared validation and canonical cursor construction stay authoritative.
    pub(super) fn try_native_query_page(
        &self,
        query: &q::Query,
        request: &q::PageRequest,
        c: &impl QueryCancel,
    ) -> Result<Option<chessdb_exec::query::MeasuredPage>> {
        self.try_native_query_page_mode(query, request, c, false)
    }
    #[cfg(feature = "research")]
    pub(super) fn try_native_query_page_full_next(
        &self,
        query: &q::Query,
        request: &q::PageRequest,
        c: &Cancel,
    ) -> Result<Option<chessdb_exec::query::MeasuredPage>> {
        self.try_native_query_page_mode(query, request, c, true)
    }
    fn try_native_query_page_mode(
        &self,
        query: &q::Query,
        request: &q::PageRequest,
        c: &impl QueryCancel,
        full_next: bool,
    ) -> Result<Option<chessdb_exec::query::MeasuredPage>> {
        // A transactionally certified all-game domain has identical membership
        // for the Games and GamesAndAnalysis scopes. The latter is the normal
        // database-listing scope for applications which also support analysis.
        // Admit only its unfiltered counted ID page here; mixed/uncertified
        // domains and all other union predicates keep canonical evaluation.
        let union_counted_all = query.eligibility() == q::Eligibility::GamesAndAnalysis
            && matches!(query.expression(), q::Expr::True)
            && request.wants_total();
        if query.sort() != q::Sort::Id
            || (query.eligibility() != q::Eligibility::Games && !union_counted_all)
        {
            return Ok(None);
        }
        let domain = self.native_domain()?;
        let all_games =
            domain.0 & GAMES != 0 || self.tables.facts.stat(self.tx).map_err(io)?.entries == 0;
        if !all_games {
            return Ok(None);
        }
        let standard = domain.0 & STANDARD != 0;
        let native = c.native();
        let all = matches!(query.expression(), q::Expr::True);
        let exact = match query.expression() {
            q::Expr::Atom(q::RecordAtom::Exists(p))
                if p.window.length() == 1
                    && standard
                    && (p.window.scope() == q::VariationScope::Mainline
                        || full_next && self.coverage.exact_positions) =>
            {
                match &p.expression {
                    q::Expr::Atom(q::BoardAtom::Exact(target)) => Some((target, p.window)),
                    _ => None,
                }
            }
            _ => None,
        };
        let root =
            exact.is_some_and(|(p, w)| w.first() == 1 && p.holds(&gigachess::Board::startpos()));
        let text = if self.coverage.metadata && domain.folded() && !self.uncertain_text {
            match query.expression() {
                q::Expr::Atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
                    field,
                    mode: chessdb::text::TextMatch::Exact,
                    value,
                })) => crate::metadata_index::folded_exact_range(*field, value),
                _ => None,
            }
        } else {
            None
        };
        let numeric = if self.coverage.metadata
            && self.narrow_rating_domain
            && matches!(
                query.expression(),
                q::Expr::Atom(q::RecordAtom::Metadata(q::MetadataAtom::Rating {
                    kind: q::RatingKind::ELO,
                    ..
                }))
            ) {
            crate::metadata_index::shared_required_number_ranges(query.expression())
                .into_iter()
                .next()
        } else {
            None
        };
        // Preserve the established lazy scan for count-free unfiltered pages.
        if !(root
            || all && request.wants_total()
            || text.is_some()
            || numeric.is_some()
            || exact.is_some() && self.coverage.exact_positions && native.is_some())
        {
            return Ok(None);
        }
        q::validate_capabilities(query, &NativeQueryCapabilities::page())
            .map_err(shared_query_error)?;
        let prepared = request
            .prepare(self.sid, query, None)
            .map_err(shared_query_error)?;
        let after = prepared.boundary().map(|k| k.id());
        let limit = request.limit();
        let mut diag = chessdb_exec::query::ExecutionDiagnostics::default();
        diag.header_only = exact.is_none();
        diag.resumed_id_scan = after.is_some() && !request.wants_total();
        let mut total = if (all || root) && request.wants_total() {
            Some(self.count()?)
        } else {
            None
        };
        // Dense IDs need no temporary sort-key vector. The shared page
        // finisher still validates every key and owns the bound cursor.
        if let Some(count) = total {
            if limit == 0 || domain.all_games() && count == self.next_id - 1 {
                c.check()?;
                let first = after.map_or(1, |id| id.0.saturating_add(1));
                let available = self.next_id.saturating_sub(first);
                let n = available.min(limit as u64) as usize;
                let more = limit != 0 && available > n as u64;
                let mut check_error = None;
                let page = prepared
                    .finish_ordered(
                        (0..n).map(|i| {
                            if i & 63 == 63 && check_error.is_none() {
                                check_error = c.check().err();
                            }
                            q::SortKey::by_id(GameId(first + i as u64))
                        }),
                        more,
                        total,
                    )
                    .map_err(shared_query_error)?;
                if let Some(error) = check_error {
                    return Err(error);
                }
                c.check()?;
                diag.matches = count;
                diag.eligible_headers = n as u64 + u64::from(more);
                diag.header_accepted = diag.eligible_headers;
                return Ok(Some(chessdb_exec::query::MeasuredPage {
                    page,
                    diagnostics: diag,
                }));
            }
        }
        let mut keys = Vec::with_capacity(limit.saturating_add(1));
        if all || root {
            if limit > 0 {
                let lower = after.map(key);
                let bounds = (
                    lower
                        .as_ref()
                        .map_or(Bound::Unbounded, |k| Bound::Excluded(k.as_slice())),
                    Bound::Unbounded,
                );
                for row in self
                    .tables
                    .header
                    .range(self.tx, &bounds)
                    .map_err(io)?
                    .take(limit + 1)
                {
                    c.check()?;
                    let (k, bytes) = row.map_err(io)?;
                    let id = GameId(u64::from_be_bytes(k.try_into().map_err(bad)?));
                    if compact_record::header_identity(bytes)?.0 != id {
                        return Err(bad("shared header identity"));
                    }
                    keys.push(q::SortKey::by_id(id));
                    diag.eligible_headers += 1;
                }
            }
        } else if let Some((lo, hi, ck)) = text {
            if request.wants_total() {
                total = Some(
                    self.tables
                        .secondary
                        .get(self.tx, &ck)
                        .map_err(io)?
                        .map(read_count)
                        .transpose()?
                        .unwrap_or(0),
                );
            }
            if limit > 0 {
                let resume = after.map(|id| {
                    let mut k = lo.clone();
                    k.extend(key(id));
                    k
                });
                let lower = resume.as_ref().map_or(Bound::Included(lo.as_slice()), |k| {
                    Bound::Excluded(k.as_slice())
                });
                for row in self
                    .tables
                    .secondary
                    .range(self.tx, &(lower, Bound::Excluded(hi.as_slice())))
                    .map_err(io)?
                    .take(limit + 1)
                {
                    c.check()?;
                    let (k, _) = row.map_err(io)?;
                    let id = crate::metadata_index::key_id(k).map_err(bad)?;
                    keys.push(q::SortKey::by_id(id));
                }
            }
        } else if let Some((lo, hi)) = numeric {
            let mut best = BTreeSet::new();
            let mut n = 0u64;
            for row in self
                .tables
                .secondary
                .range(
                    self.tx,
                    &(
                        Bound::Included(lo.as_slice()),
                        Bound::Excluded(hi.as_slice()),
                    ),
                )
                .map_err(io)?
            {
                c.check()?;
                let (k, _) = row.map_err(io)?;
                let id = crate::metadata_index::key_id(k).map_err(bad)?;
                n = n
                    .checked_add(1)
                    .ok_or_else(|| bad("rating count overflow"))?;
                if limit > 0 && after.is_none_or(|a| id > a) {
                    best.insert(q::SortKey::by_id(id));
                    if best.len() > limit + 1 {
                        best.pop_last();
                    }
                }
            }
            total = request.wants_total().then_some(n);
            keys.extend(best);
        } else if let Some((target, window)) = exact {
            let native = native.expect("checked native cancellation");
            let index = Lmdb {
                table: self.tables.index,
                tx: self.tx,
            };
            if request.wants_total()
                && window.scope() == q::VariationScope::Mainline
                && window.first() == 1
                && window.last() == u16::MAX
            {
                total = mutable::shared_cached_mainline_count(&index, target, native)?;
            }
            // Indexed counts cover the whole selection; only the page suffix
            // needs reading when a complete cached count was available.
            if limit > 0 || total.is_none() {
                let scan_all = request.wants_total() && total.is_none();
                let mut n = 0u64;
                mutable::visit_shared_exact_groups(
                    &index,
                    self,
                    target,
                    native,
                    if scan_all { None } else { after },
                    |hits| {
                        c.check()?;
                        let yes = hits.iter().any(|h| {
                            (window.scope() == q::VariationScope::AllVariations
                                || h.variation.is_empty())
                                && {
                                    let label = 1 + h.ply.saturating_sub(1) / 2;
                                    (u32::from(window.first())..=u32::from(window.last()))
                                        .contains(&label)
                                }
                        });
                        if yes {
                            n = n
                                .checked_add(1)
                                .ok_or_else(|| bad("position count overflow"))?;
                            let id = hits[0].game;
                            if limit > 0 && keys.len() <= limit && after.is_none_or(|a| id > a) {
                                keys.push(q::SortKey::by_id(id));
                            }
                        }
                        Ok(scan_all || keys.len() <= limit)
                    },
                )?;
                if scan_all {
                    total = Some(n);
                }
            }
        }
        c.check()?;
        let more = keys.len() > limit;
        keys.truncate(limit);
        diag.matches = total.unwrap_or(keys.len() as u64 + u64::from(more));
        diag.header_accepted = diag.eligible_headers;
        let page = prepared
            .finish_ordered(keys.into_iter(), more, total)
            .map_err(shared_query_error)?;
        Ok(Some(chessdb_exec::query::MeasuredPage {
            page,
            diagnostics: diag,
        }))
    }
}

impl Pinned<'_> {
    /// Native opening membership/ID pages. The shared opening selection and
    /// target-bound cursor are still validated. Score/rating aggregates and
    /// non-ID rankings remain in ChessDB Exec.
    pub(crate) fn try_native_opening_rows(
        &self,
        query: &q::Query,
        target: &q::ExactPosition,
        request: &q::PageRequest,
        c: &Cancel,
    ) -> Result<Option<q::OpeningRows>> {
        c.check()?;
        if query.sort() != q::Sort::Id
            || query.eligibility() != q::Eligibility::Games
            || query.projection() != q::Projection::Ids
            || !matches!(query.expression(), q::Expr::True)
        {
            return Ok(None);
        }
        let domain = self.native_domain()?;
        if !domain.all_games() && self.tables.facts.stat(self.tx).map_err(io)?.entries != 0 {
            return Ok(None);
        }
        let root = domain.standard() && target.holds(&gigachess::Board::startpos());
        if !root && !self.coverage.exact_positions {
            return Ok(None);
        }
        // Explorer validation also rejects unsupported projection/selection.
        let _validator = chessdb_exec::query::ExplorerCollector::new_mode(
            self.sid,
            query,
            target,
            request,
            &NativeQueryCapabilities::page(),
            chessdb_exec::query::ExplorerOutput::Rows,
        )
        .map_err(shared_query_error)?;
        let prepared = request
            .prepare(self.sid, query, Some(target))
            .map_err(shared_query_error)?;
        let after = prepared.boundary().map(|k| k.id());
        let limit = request.limit();
        let mut rows = Vec::with_capacity(limit + 1);
        let mut total = None;
        if root {
            if request.wants_total() {
                total = Some(self.count()?);
            }
            if limit > 0 {
                let lower = after.map(key);
                let bounds = (
                    lower
                        .as_ref()
                        .map_or(Bound::Unbounded, |k| Bound::Excluded(k.as_slice())),
                    Bound::Unbounded,
                );
                for record in self
                    .tables
                    .header
                    .range(self.tx, &bounds)
                    .map_err(io)?
                    .take(limit + 1)
                {
                    c.check()?;
                    let (k, bytes) = record.map_err(io)?;
                    let id = GameId(u64::from_be_bytes(k.try_into().map_err(bad)?));
                    let (actual, plies) = compact_record::header_identity(bytes)?;
                    if actual != id {
                        return Err(bad("opening header identity"));
                    }
                    let (start, words) = self.tables.borrowed_moves(self.tx, id, plies)?;
                    if start != Start::Standard {
                        return Err(bad("opening standard-start proof"));
                    }
                    rows.push(q::ExplorerRow {
                        id,
                        ply: 0,
                        next: words.get(..2).map(|b| u16::from_le_bytes([b[0], b[1]])),
                    });
                }
            }
        } else {
            let index = Lmdb {
                table: self.tables.index,
                tx: self.tx,
            };
            if request.wants_total() {
                total = mutable::shared_cached_mainline_count(&index, target, c)?;
            }
            if limit > 0 || total.is_none() {
                let scan_all = request.wants_total() && total.is_none();
                let mut n = 0u64;
                mutable::visit_shared_exact_groups(
                    &index,
                    self,
                    target,
                    c,
                    if scan_all { None } else { after },
                    |hits| {
                        c.check()?;
                        if let Some(hit) = hits
                            .iter()
                            .filter(|h| h.variation.is_empty())
                            .min_by_key(|h| h.ply)
                        {
                            n = n
                                .checked_add(1)
                                .ok_or_else(|| bad("opening count overflow"))?;
                            if limit > 0
                                && rows.len() <= limit
                                && after.is_none_or(|a| hit.game > a)
                            {
                                rows.push(q::ExplorerRow {
                                    id: hit.game,
                                    ply: hit.ply,
                                    next: hit.next,
                                });
                            }
                        }
                        Ok(scan_all || rows.len() <= limit)
                    },
                )?;
                if scan_all {
                    total = Some(n);
                }
            }
        }
        c.check()?;
        let more = rows.len() > limit;
        rows.truncate(limit);
        let page = prepared
            .finish_ordered(rows.iter().map(|r| q::SortKey::by_id(r.id)), more, total)
            .map_err(shared_query_error)?;
        Ok(Some(q::OpeningRows {
            snapshot: self.sid,
            rows,
            page,
        }))
    }
}
