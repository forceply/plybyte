//! Experimental typed native query contracts. No database layout or replay
//! engine here. Legacy dialog adapters remain separate migration surfaces.
use crate::matcher;
use crate::text::{Needle, TextMatch, fold_into};
use crate::{Fragment, GameId, MoveNumbering, OccurrenceRef, PositionQuery, ValidationError};
use gigachess::{Board, Color, Role};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum QueryError {
    Invalid(&'static str),
    Unsupported(&'static str),
    Undecodable(&'static str),
    Cancelled,
    StaleCursor,
    CursorQueryMismatch,
    SnapshotConflict,
    ResourceLimit,
    Backend,
}
impl From<ValidationError> for QueryError {
    fn from(e: ValidationError) -> Self {
        match e {
            ValidationError::Invalid(s) => Self::Invalid(s),
            ValidationError::Unsupported(s) => Self::Unsupported(s),
        }
    }
}
impl std::fmt::Display for QueryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for QueryError {}
pub type Result<T> = std::result::Result<T, QueryError>;

/// Strong Kleene logic: missing data does not turn into a positive match
/// under negation. Only Yes selects a record. Explicit Missing tests absence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Truth {
    No,
    Yes,
    Unknown,
}
impl Truth {
    pub fn known(b: bool) -> Self {
        if b { Self::Yes } else { Self::No }
    }
    pub fn negate(self) -> Self {
        match self {
            Self::No => Self::Yes,
            Self::Yes => Self::No,
            Self::Unknown => Self::Unknown,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Expr<A> {
    True,
    False,
    Atom(A),
    All(Vec<Self>),
    Any(Vec<Self>),
    Not(Box<Self>),
}
impl<A> Expr<A> {
    pub fn atom(a: A) -> Self {
        Self::Atom(a)
    }
    pub fn and(self, other: Self) -> Self {
        Self::All(vec![self, other])
    }
    pub fn or(self, other: Self) -> Self {
        Self::Any(vec![self, other])
    }
    pub fn negate(self) -> Self {
        Self::Not(Box::new(self))
    }
    /// Validate every leaf, even those hidden by Boolean short-circuiting.
    /// Bound depth and total nodes before recursive compilation/evaluation.
    pub fn validate(&self, mut leaf: impl FnMut(&A) -> Result<()>) -> Result<()> {
        fn walk<A>(
            x: &Expr<A>,
            depth: usize,
            n: &mut usize,
            leaf: &mut impl FnMut(&A) -> Result<()>,
        ) -> Result<()> {
            *n += 1;
            if depth > 32 || *n > 4096 {
                return Err(QueryError::ResourceLimit);
            }
            match x {
                Expr::Atom(a) => leaf(a),
                Expr::All(v) | Expr::Any(v) => {
                    if v.is_empty() {
                        return Err(QueryError::Invalid("empty Boolean group"));
                    }
                    for child in v {
                        walk(child, depth + 1, n, leaf)?;
                    }
                    Ok(())
                }
                Expr::Not(a) => walk(a, depth + 1, n, leaf),
                _ => Ok(()),
            }
        }
        walk(self, 0, &mut 0, &mut leaf)
    }
    fn compile<B>(&self, f: &mut impl FnMut(&A) -> Result<B>) -> Result<Expr<B>> {
        Ok(match self {
            Self::True => Expr::True,
            Self::False => Expr::False,
            Self::Atom(a) => Expr::Atom(f(a)?),
            Self::All(v) => Expr::All(v.iter().map(|a| a.compile(f)).collect::<Result<_>>()?),
            Self::Any(v) => Expr::Any(v.iter().map(|a| a.compile(f)).collect::<Result<_>>()?),
            Self::Not(a) => Expr::Not(Box::new(a.compile(f)?)),
        })
    }
    fn evaluate(&self, f: &mut impl FnMut(&A) -> Result<Truth>) -> Result<Truth> {
        Ok(match self {
            Self::True => Truth::Yes,
            Self::False => Truth::No,
            Self::Atom(a) => f(a)?,
            Self::Not(a) => a.evaluate(f)?.negate(),
            Self::All(v) => {
                let mut unknown = false;
                for a in v {
                    match a.evaluate(f)? {
                        Truth::No => return Ok(Truth::No),
                        Truth::Unknown => unknown = true,
                        Truth::Yes => {}
                    }
                }
                if unknown { Truth::Unknown } else { Truth::Yes }
            }
            Self::Any(v) => {
                let mut unknown = false;
                for a in v {
                    match a.evaluate(f)? {
                        Truth::Yes => return Ok(Truth::Yes),
                        Truth::Unknown => unknown = true,
                        Truth::No => {}
                    }
                }
                if unknown { Truth::Unknown } else { Truth::No }
            }
        })
    }
}

/// Missing, native undecodable, and backend unsupported are not equivalent.
/// A backend must preflight unsupported fields; a decode error is reported
/// when a needed field is read, never converted to Missing or false.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fact<T> {
    Value(T),
    Missing,
    Undecodable,
    Unsupported,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TextField {
    White,
    Black,
    Event,
    Site,
    Eco,
    Round,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NumberField {
    Year,
    WhiteElo,
    BlackElo,
    MainlinePlies,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Field {
    Text(TextField),
    Number(NumberField),
}
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MetadataAtom {
    Text {
        field: TextField,
        mode: TextMatch,
        value: String,
    },
    Number {
        field: NumberField,
        min: Option<u32>,
        max: Option<u32>,
    },
    Missing(Field),
    Present(Field),
}
impl MetadataAtom {
    fn field(&self) -> Field {
        match self {
            Self::Text { field, .. } => Field::Text(*field),
            Self::Number { field, .. } => Field::Number(*field),
            Self::Missing(f) | Self::Present(f) => *f,
        }
    }
    fn validate(&self) -> Result<()> {
        match self {
            Self::Text { mode, value, .. }
                if value.len() > 16384 || Needle::new(value, *mode).is_none() =>
            {
                Err(QueryError::Invalid("blank or oversized text predicate"))
            }
            Self::Number { min, max, .. }
                if min.is_none() && max.is_none() || min.zip(*max).is_some_and(|(a, b)| a > b) =>
            {
                Err(QueryError::Invalid("invalid numeric bounds"))
            }
            _ => Ok(()),
        }
    }
}
pub trait MetadataView {
    fn text(&self, field: TextField) -> Fact<&str>;
    fn number(&self, field: NumberField) -> Fact<u32>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RecordKind {
    Game,
    Analysis,
    GuidingText,
    Inactive,
    NonPlayable,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Eligibility {
    #[default]
    Games,
    Analysis,
    GamesAndAnalysis,
    GuidingTexts,
}
impl Eligibility {
    pub fn accepts(self, kind: RecordKind) -> bool {
        matches!(
            (self, kind),
            (Self::Games | Self::GamesAndAnalysis, RecordKind::Game)
                | (
                    Self::Analysis | Self::GamesAndAnalysis,
                    RecordKind::Analysis
                )
                | (Self::GuidingTexts, RecordKind::GuidingText)
        )
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct FragmentCondition {
    pub look_for: Fragment,
    pub alternatives: Fragment,
    pub exclude: Fragment,
    pub mirror_horizontal: bool,
    pub mirror_vertical: bool,
}
impl FragmentCondition {
    pub fn new(look_for: Fragment) -> Self {
        Self {
            look_for,
            ..Self::default()
        }
    }
    fn legacy(&self) -> PositionQuery {
        PositionQuery {
            look_for: self.look_for.clone(),
            or: self.alternatives.clone(),
            exclude: self.exclude.clone(),
            mirror_horizontal: self.mirror_horizontal,
            mirror_vertical: self.mirror_vertical,
            ..PositionQuery::default()
        }
    }
}
/// Only existing, qualified pure role-count/exact-pawn primitives here.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum BoardAtom {
    Fragment(FragmentCondition),
    RoleCount {
        color: Color,
        role: Role,
        min: u8,
        max: u8,
    },
    PawnMask {
        color: Color,
        mask: u64,
    },
}
impl BoardAtom {
    fn validate(&self) -> Result<()> {
        match self {
            Self::Fragment(f) => f.legacy().validate().map_err(Into::into),
            Self::RoleCount { min, max, .. } if min > max || *max > 64 => {
                Err(QueryError::Invalid("role count bounds"))
            }
            _ => Ok(()),
        }
    }
}
#[derive(Clone, Debug)]
enum BoardOp {
    Fragment(matcher::Pattern),
    RoleCount(Color, Role, u8, u8),
    PawnMask(Color, u64),
}
pub struct CompiledBoard(Expr<BoardOp>);
impl CompiledBoard {
    pub fn new(expr: &Expr<BoardAtom>) -> Result<Self> {
        expr.validate(BoardAtom::validate)?;
        Ok(Self(expr.compile(&mut |a| {
            Ok(match a {
                BoardAtom::Fragment(f) => BoardOp::Fragment(matcher::Pattern::new(&f.legacy())),
                BoardAtom::RoleCount {
                    color,
                    role,
                    min,
                    max,
                } => BoardOp::RoleCount(*color, *role, *min, *max),
                BoardAtom::PawnMask { color, mask } => BoardOp::PawnMask(*color, *mask),
            })
        })?))
    }
    pub fn holds(&self, board: &Board) -> bool {
        self.0
            .evaluate(&mut |a| {
                Ok(Truth::known(match a {
                    BoardOp::Fragment(p) => p.holds(board),
                    BoardOp::RoleCount(c, r, min, max) => {
                        matcher::material_holds(board, *c, *r, *min, *max)
                    }
                    BoardOp::PawnMask(c, m) => matcher::pawns_hold(board, *c, Some(*m)),
                }))
            })
            .expect("pure board evaluation")
            == Truth::Yes
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum VariationScope {
    Mainline,
    AllVariations,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    first: u16,
    last: u16,
    length: u16,
    numbering: MoveNumbering,
    scope: VariationScope,
}
impl Window {
    pub fn new(
        first: u16,
        last: u16,
        length: u16,
        numbering: MoveNumbering,
        scope: VariationScope,
    ) -> Result<Self> {
        if first == 0 || first > last || length == 0 {
            return Err(QueryError::Invalid("invalid move window"));
        }
        Ok(Self {
            first,
            last,
            length,
            numbering,
            scope,
        })
    }
    pub fn first(self) -> u16 {
        self.first
    }
    pub fn last(self) -> u16 {
        self.last
    }
    pub fn length(self) -> u16 {
        self.length
    }
    pub fn numbering(self) -> MoveNumbering {
        self.numbering
    }
    pub fn scope(self) -> VariationScope {
        self.scope
    }
}
/// Copy the state at a variation's parent position and restore that state
/// on branch entry. Never carry a run from a sibling. Backends supply the
/// counted move label (initial position or move just played).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Persistence {
    run: u16,
    last_ply: Option<u32>,
    start: u32,
}
impl Persistence {
    pub fn observe(
        &mut self,
        window: Window,
        ply: u32,
        move_number: u16,
        matched: bool,
    ) -> Option<u32> {
        if self.last_ply.and_then(|n| n.checked_add(1)) != Some(ply) {
            self.run = 0;
        }
        self.last_ply = Some(ply);
        let matched = matched && (window.first..=window.last).contains(&move_number);
        if matched && self.run == 0 {
            self.start = ply;
        }
        self.run = matcher::persistence(self.run, matched);
        (self.run >= window.length).then_some(self.start)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PositionSearch {
    pub expression: Expr<BoardAtom>,
    pub window: Window,
}
impl PositionSearch {
    pub fn new(expression: Expr<BoardAtom>, window: Window) -> Result<Self> {
        expression.validate(BoardAtom::validate)?;
        Ok(Self { expression, window })
    }
}
/// Exists(A) AND Exists(B) is independent record-level existence.
/// Exists(A AND B) tests a simultaneous board and one persistence run.
/// NOT Exists(A) means no qualifying witness, not Exists(NOT A).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RecordAtom {
    Metadata(MetadataAtom),
    Exists(PositionSearch),
    Terminal(crate::metadata::Ending),
}
/// Witnesses are attributed to a compiled existential clause; no arbitrary
/// board is returned for a record-level Boolean expression. Absence and
/// negative existential conclusions have no positive occurrence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WitnessRef<'a> {
    pub clause: u32,
    pub endpoint: OccurrenceRef<'a>,
    pub start_ply: u32,
}
impl WitnessRef<'_> {
    pub fn well_formed(&self) -> bool {
        self.endpoint.well_formed() && self.start_ply <= self.endpoint.ply
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Projection {
    #[default]
    Ids,
    FirstWitnessPerClause,
    AllWitnesses,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Sort {
    #[default]
    Id,
    YearAscending,
    YearDescending,
    WhiteEloDescending,
}
impl Sort {
    fn field(self) -> Option<NumberField> {
        match self {
            Self::Id => None,
            Self::YearAscending | Self::YearDescending => Some(NumberField::Year),
            Self::WhiteEloDescending => Some(NumberField::WhiteElo),
        }
    }
    /// Missing sort keys last in either direction, ascending ID tie break.
    pub fn key(self, id: GameId, view: &impl MetadataView) -> Result<SortKey> {
        let value = if let Some(f) = self.field() {
            match view.number(f) {
                Fact::Value(n) => Some(n),
                Fact::Missing => None,
                Fact::Undecodable => return Err(QueryError::Undecodable("sort field")),
                Fact::Unsupported => return Err(QueryError::Unsupported("sort field")),
            }
        } else {
            Some(0)
        };
        Ok(SortKey {
            missing: value.is_none(),
            value: value.map_or(0, |n| {
                if matches!(self, Self::YearDescending | Self::WhiteEloDescending) {
                    u32::MAX - n
                } else {
                    n
                }
            }),
            id,
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    expression: Expr<RecordAtom>,
    eligibility: Eligibility,
    sort: Sort,
    projection: Projection,
}
impl Query {
    pub fn new(expression: Expr<RecordAtom>) -> Self {
        Self {
            expression,
            eligibility: Eligibility::Games,
            sort: Sort::Id,
            projection: Projection::Ids,
        }
    }
    pub fn with_eligibility(mut self, v: Eligibility) -> Self {
        self.eligibility = v;
        self
    }
    pub fn with_sort(mut self, v: Sort) -> Self {
        self.sort = v;
        self
    }
    pub fn with_projection(mut self, v: Projection) -> Self {
        self.projection = v;
        self
    }
    pub fn eligibility(&self) -> Eligibility {
        self.eligibility
    }
    pub fn sort(&self) -> Sort {
        self.sort
    }
    pub fn projection(&self) -> Projection {
        self.projection
    }
    pub fn expression(&self) -> &Expr<RecordAtom> {
        &self.expression
    }
    pub fn validate(&self) -> Result<()> {
        self.expression.validate(|a| match a {
            RecordAtom::Metadata(m) => m.validate(),
            RecordAtom::Exists(p) => p.expression.validate(BoardAtom::validate),
            RecordAtom::Terminal(_) => Ok(()),
        })
    }
}

/// Semantic support is separate from acceleration and ownership. Backends
/// implement this check before accessing records, including empty databases.
pub trait Capabilities {
    fn field(&self, field: Field) -> bool;
    fn eligibility(&self, scope: Eligibility) -> bool;
    fn sort(&self, sort: Sort) -> bool;
}
#[derive(Clone, Debug)]
enum MetadataOp {
    Text(TextField, Needle),
    Number(NumberField, Option<u32>, Option<u32>),
    Presence(Field, bool),
}
pub struct CompiledMetadata(Expr<MetadataOp>);
fn fact<T>(f: Fact<T>, test: impl FnOnce(T) -> bool) -> Result<Truth> {
    match f {
        Fact::Value(v) => Ok(Truth::known(test(v))),
        Fact::Missing => Ok(Truth::Unknown),
        Fact::Undecodable => Err(QueryError::Undecodable("metadata field")),
        Fact::Unsupported => Err(QueryError::Unsupported("metadata field")),
    }
}
fn presence<T>(f: Fact<T>, want_present: bool) -> Result<Truth> {
    match f {
        Fact::Value(_) => Ok(Truth::known(want_present)),
        Fact::Missing => Ok(Truth::known(!want_present)),
        Fact::Undecodable => Err(QueryError::Undecodable("metadata presence")),
        Fact::Unsupported => Err(QueryError::Unsupported("metadata presence")),
    }
}
impl CompiledMetadata {
    /// This execution slice is deliberately metadata-only. Full expressions
    /// have one syntax; unimplemented temporal/terminal projection is refused
    /// rather than silently evaluated as an empty set.
    pub fn new(query: &Query, caps: &impl Capabilities) -> Result<Self> {
        query.validate()?;
        if !caps.eligibility(query.eligibility)
            || !caps.sort(query.sort)
            || query.projection != Projection::Ids
            || query
                .sort
                .field()
                .is_some_and(|f| !caps.field(Field::Number(f)))
        {
            return Err(QueryError::Unsupported("query output/scope/sort"));
        }
        Ok(Self(query.expression.compile(&mut |a| {
            let RecordAtom::Metadata(m) = a else {
                return Err(QueryError::Unsupported("non-metadata execution"));
            };
            if !caps.field(m.field()) {
                return Err(QueryError::Unsupported("metadata field"));
            }
            Ok(match m {
                MetadataAtom::Text { field, mode, value } => {
                    MetadataOp::Text(*field, Needle::new(value, *mode).expect("validated needle"))
                }
                MetadataAtom::Number { field, min, max } => MetadataOp::Number(*field, *min, *max),
                MetadataAtom::Missing(f) => MetadataOp::Presence(*f, false),
                MetadataAtom::Present(f) => MetadataOp::Presence(*f, true),
            })
        })?))
    }
    pub fn evaluate(&self, view: &impl MetadataView, scratch: &mut String) -> Result<Truth> {
        self.0.evaluate(&mut |a| match a {
            MetadataOp::Text(f, n) => fact(view.text(*f), |v| {
                scratch.clear();
                fold_into(v, scratch);
                n.matches_folded(scratch)
            }),
            MetadataOp::Number(f, min, max) => fact(view.number(*f), |v| {
                min.is_none_or(|n| v >= n) && max.is_none_or(|n| v <= n)
            }),
            MetadataOp::Presence(Field::Text(f), p) => presence(view.text(*f), *p),
            MetadataOp::Presence(Field::Number(f), p) => presence(view.number(*f), *p),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub source: [u8; 16],
    pub generation: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SortKey {
    missing: bool,
    value: u32,
    id: GameId,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cursor {
    snapshot: Snapshot,
    query: Query,
    after: SortKey,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageRequest {
    limit: usize,
    after: Option<Cursor>,
    exact_total: bool,
}
impl PageRequest {
    pub fn new(limit: usize) -> Result<Self> {
        if !(1..=1000).contains(&limit) {
            return Err(QueryError::Invalid("page size 1..1000"));
        }
        Ok(Self {
            limit,
            after: None,
            exact_total: false,
        })
    }
    pub fn after(mut self, cursor: Cursor) -> Self {
        self.after = Some(cursor);
        self
    }
    pub fn with_total(mut self) -> Self {
        self.exact_total = true;
        self
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub ids: Vec<GameId>,
    pub next: Option<Cursor>,
    pub exact_total: Option<u64>,
}
/// Bounded top-(limit+1) native ID collector. No headers/hits materialized.
/// All eligible matches must be visited for exact totals; the caller may
/// stop after a proved extra match only on an ordered-ID scan.
pub struct PageCollector<'a> {
    snapshot: Snapshot,
    query: &'a Query,
    request: &'a PageRequest,
    keys: BTreeSet<SortKey>,
    total: u64,
}
impl<'a> PageCollector<'a> {
    pub fn new(snapshot: Snapshot, query: &'a Query, request: &'a PageRequest) -> Result<Self> {
        if let Some(c) = &request.after {
            if c.snapshot != snapshot {
                return Err(QueryError::StaleCursor);
            }
            if c.query != *query {
                return Err(QueryError::CursorQueryMismatch);
            }
        }
        Ok(Self {
            snapshot,
            query,
            request,
            keys: BTreeSet::new(),
            total: 0,
        })
    }
    pub fn push(&mut self, id: GameId, view: &impl MetadataView) -> Result<()> {
        self.total = self.total.checked_add(1).ok_or(QueryError::ResourceLimit)?;
        let k = self.query.sort.key(id, view)?;
        if self.request.after.as_ref().is_some_and(|c| k <= c.after) {
            return Ok(());
        }
        self.keys.insert(k);
        if self.keys.len() > self.request.limit + 1 {
            self.keys.pop_last();
        }
        Ok(())
    }
    pub fn ordered_id_complete(&self) -> bool {
        self.query.sort == Sort::Id
            && !self.request.exact_total
            && self.keys.len() > self.request.limit
    }
    pub fn finish(mut self) -> Page {
        let more = self.keys.len() > self.request.limit;
        if more {
            self.keys.pop_last();
        }
        let next = if more {
            self.keys.last().map(|k| Cursor {
                snapshot: self.snapshot,
                query: self.query.clone(),
                after: *k,
            })
        } else {
            None
        };
        Page {
            ids: self.keys.into_iter().map(|k| k.id).collect(),
            next,
            exact_total: self.request.exact_total.then_some(self.total),
        }
    }
}
/// Borrowed cancellation; checked before validation/IO and between records,
/// and by native replay at its usual bounded polling points.
#[derive(Clone, Copy, Default)]
pub struct Cancellation<'a>(pub Option<&'a (dyn Fn() -> bool + Sync)>);
impl Cancellation<'_> {
    pub fn check(self) -> Result<()> {
        if self.0.is_some_and(|f| f()) {
            Err(QueryError::Cancelled)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Caps;
    impl Capabilities for Caps {
        fn field(&self, f: Field) -> bool {
            f != Field::Text(TextField::Round)
        }
        fn eligibility(&self, s: Eligibility) -> bool {
            s != Eligibility::GuidingTexts
        }
        fn sort(&self, _: Sort) -> bool {
            true
        }
    }
    struct View<'a> {
        event: Fact<&'a str>,
        site: Fact<&'a str>,
        year: Fact<u32>,
    }
    impl MetadataView for View<'_> {
        fn text(&self, f: TextField) -> Fact<&str> {
            match f {
                TextField::Event => self.event,
                TextField::Site => self.site,
                _ => Fact::Missing,
            }
        }
        fn number(&self, f: NumberField) -> Fact<u32> {
            if f == NumberField::Year {
                self.year
            } else {
                Fact::Missing
            }
        }
    }
    fn text(f: TextField, v: &str) -> Expr<RecordAtom> {
        Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
            field: f,
            mode: TextMatch::Exact,
            value: v.into(),
        }))
    }
    fn missing(f: Field) -> Expr<RecordAtom> {
        Expr::atom(RecordAtom::Metadata(MetadataAtom::Missing(f)))
    }
    #[test]
    fn metadata_boolean_missing_and_preflight() {
        let event = text(TextField::Event, "Zürich");
        let site = text(TextField::Site, "Paris");
        let eval = |e: Expr<RecordAtom>, v: &View| {
            CompiledMetadata::new(&Query::new(e), &Caps)
                .unwrap()
                .evaluate(v, &mut String::new())
        };
        let v = View {
            event: Fact::Value("ZURICH"),
            site: Fact::Missing,
            year: Fact::Missing,
        };
        assert_eq!(
            eval(event.clone().and(site.clone()), &v),
            Ok(Truth::Unknown)
        );
        assert_eq!(eval(event.clone().or(site.clone()), &v), Ok(Truth::Yes));
        assert_eq!(eval(site.clone().negate(), &v), Ok(Truth::Unknown));
        assert_eq!(
            eval(event.clone().and(missing(Field::Text(TextField::Site))), &v),
            Ok(Truth::Yes)
        );
        let v = View {
            site: Fact::Value("Zürich"),
            event: Fact::Value("Paris"),
            year: Fact::Missing,
        };
        assert_eq!(eval(event.clone(), &v), Ok(Truth::No));
        assert_eq!(eval(site, &v), Ok(Truth::No));
        let v = View {
            site: Fact::Undecodable,
            ..v
        };
        assert!(matches!(
            eval(missing(Field::Text(TextField::Site)), &v),
            Err(QueryError::Undecodable(_))
        ));
        let hidden = Query::new(Expr::True.or(text(TextField::Round, "1")));
        assert!(matches!(
            CompiledMetadata::new(&hidden, &Caps),
            Err(QueryError::Unsupported(_))
        ));
        let invalid = Query::new(Expr::False.and(text(TextField::Event, " ")));
        assert!(matches!(
            CompiledMetadata::new(&invalid, &Caps),
            Err(QueryError::Invalid(_))
        ));
        let mut deep = Expr::True;
        for _ in 0..33 {
            deep = deep.negate();
        }
        assert_eq!(Query::new(deep).validate(), Err(QueryError::ResourceLimit));
    }
    #[test]
    fn independent_and_simultaneous_position_conditions_differ() {
        // White rook is present on one board, zero white pawns on the other.
        let boards = [
            gigachess::fen::parse_fen("4k3/8/8/8/8/8/P7/R3K3 w - - 0 1").unwrap(),
            gigachess::fen::parse_fen("4k3/8/8/8/8/8/8/4K3 w - - 0 1").unwrap(),
        ];
        let rook = Expr::atom(BoardAtom::RoleCount {
            color: Color::White,
            role: Role::Rook,
            min: 1,
            max: 1,
        });
        let pawnless = Expr::atom(BoardAtom::PawnMask {
            color: Color::White,
            mask: 0,
        });
        let a = CompiledBoard::new(&rook).unwrap();
        let b = CompiledBoard::new(&pawnless).unwrap();
        assert!(boards.iter().any(|x| a.holds(x)) && boards.iter().any(|x| b.holds(x)));
        let together = CompiledBoard::new(&rook.clone().and(pawnless)).unwrap();
        assert!(!boards.iter().any(|x| together.holds(x)));
        let not_rook = CompiledBoard::new(&rook.negate()).unwrap();
        assert!(boards.iter().any(|x| not_rook.holds(x)));
        assert!(boards.iter().any(|x| a.holds(x)));
    }
    #[test]
    fn windows_and_branch_prefix_are_local() {
        let w = Window::new(
            2,
            3,
            2,
            MoveNumbering::Relative,
            VariationScope::AllVariations,
        )
        .unwrap();
        let mut state = Persistence::default();
        assert_eq!(state.observe(w, 0, 1, true), None);
        assert_eq!(state.observe(w, 1, 2, true), None);
        let prefix = state;
        assert_eq!(state.observe(w, 2, 2, true), Some(1));
        assert_eq!(state.observe(w, 3, 4, true), None);
        let mut sibling = prefix;
        assert_eq!(sibling.observe(w, 2, 2, false), None);
        assert_eq!(sibling.observe(w, 3, 3, true), None);
        assert_eq!(sibling.observe(w, 4, 3, true), Some(3));
        assert_eq!(sibling.observe(w, 7, 3, true), None);
    }
    #[test]
    fn ordered_pages_missing_last_snapshot_and_query_bound() {
        let q = Query::new(Expr::True).with_sort(Sort::YearDescending);
        let snap = Snapshot {
            source: [1; 16],
            generation: 2,
        };
        let request = PageRequest::new(2).unwrap().with_total();
        let mut p = PageCollector::new(snap, &q, &request).unwrap();
        let rows = [
            (4, Fact::Missing),
            (3, Fact::Value(2025)),
            (2, Fact::Value(2025)),
            (1, Fact::Value(1999)),
        ];
        for (id, year) in rows {
            p.push(
                GameId(id),
                &View {
                    event: Fact::Missing,
                    site: Fact::Missing,
                    year,
                },
            )
            .unwrap();
        }
        let page = p.finish();
        assert_eq!(page.ids, vec![GameId(2), GameId(3)]);
        assert_eq!(page.exact_total, Some(4));
        let request = PageRequest::new(3)
            .unwrap()
            .after(page.next.unwrap())
            .with_total();
        assert!(matches!(
            PageCollector::new(
                Snapshot {
                    generation: 3,
                    ..snap
                },
                &q,
                &request
            ),
            Err(QueryError::StaleCursor)
        ));
        assert!(matches!(
            PageCollector::new(snap, &q.clone().with_sort(Sort::Id), &request),
            Err(QueryError::CursorQueryMismatch)
        ));
        let mut p = PageCollector::new(snap, &q, &request).unwrap();
        for (id, year) in rows {
            p.push(
                GameId(id),
                &View {
                    event: Fact::Missing,
                    site: Fact::Missing,
                    year,
                },
            )
            .unwrap();
        }
        assert_eq!(
            p.finish(),
            Page {
                ids: vec![GameId(1), GameId(4)],
                next: None,
                exact_total: Some(4)
            }
        );
        assert_eq!(
            Cancellation(Some(&|| true)).check(),
            Err(QueryError::Cancelled)
        );
        assert!(!Eligibility::GamesAndAnalysis.accepts(RecordKind::Inactive));
    }
}
