//! Format-independent annotation predicates and borrowed evidence.
//! An empty, completely decoded source is a definite negative. Unknown
//! kinds/attachments are not evidence of absence.
use crate::query::{Cancellation, QueryError, Result, Truth};
use crate::text::{Needle, TextMatch, fold_into};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Kind {
    Text,
    Symbol,
    ColoredSquare,
    ColoredArrow,
    Training,
    Multimedia,
    PawnStructure,
    PiecePath,
    CriticalPosition,
    Medal,
    Clock,
    Evaluation,
}
/// The inventory a native annotation query actually observes. This is a
/// capability of the reader, not a claim that every item is understood.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Inventory {
    /// No qualified coverage claim.
    #[default]
    Unspecified,
    /// The stored logical representation only. Original source annotations
    /// may have been omitted or transformed by import/export.
    StoredLogical,
    /// The original native annotation inventory available in this snapshot.
    /// Unknown kinds, unresolved attachments and corrupt data retain their
    /// separate truth/error semantics.
    NativeSource,
}
/// Scope applies to annotation attachment, not record eligibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Scope {
    Any,
    Record,
    Initial,
    MainlineMove,
    VariationMove,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Placement {
    Before,
    After,
    Unspecified,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attachment<'a> {
    Record,
    Initial {
        path: &'a [u32],
    },
    Move {
        path: &'a [u32],
        ply: u32,
        placement: Placement,
    },
    /// A known move attachment whose branch has not been resolved.
    UnresolvedMove {
        stored_index: u32,
        placement: Placement,
    },
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value<'a> {
    Text(&'a str),
    Symbol(u16),
    Symbols(&'a [u16]),
    Kind(Kind),
    /// The native item is present, but its logical type is unknown.
    Opaque,
    /// A verified kind outside the current logical vocabulary.
    OtherKnown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeProvenance<'a> {
    pub format: &'a str,
    pub code: u16,
    pub offset: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnnotationRef<'a> {
    pub attachment: Attachment<'a>,
    pub value: Value<'a>,
    pub provenance: Option<NativeProvenance<'a>>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Criterion {
    Any,
    Kind(Kind),
    Text { value: String, mode: TextMatch },
    WholeWord(String),
    Symbol(u16),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Predicate {
    pub scope: Scope,
    pub criterion: Criterion,
}
impl Predicate {
    pub fn validate(&self) -> Result<()> {
        match &self.criterion {
            Criterion::Text { value, mode }
                if value.len() > 16384 || Needle::new(value, *mode).is_none() =>
            {
                Err(QueryError::Invalid("blank or oversized annotation text"))
            }
            Criterion::WholeWord(value)
                if value.len() > 16384 || Needle::new(value, TextMatch::Contains).is_none() =>
            {
                Err(QueryError::Invalid("blank or oversized annotation text"))
            }
            Criterion::Symbol(0) => Err(QueryError::Invalid("zero annotation symbol")),
            _ => Ok(()),
        }
    }
}
/// Select payloads needed by the caller. Kind/presence-only readers
/// can skip decoding text or expanding symbol groups. They still validate
/// native framing and must not silently drop undecodable items.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Demand {
    pub text: bool,
    pub symbols: bool,
}
impl Demand {
    pub const ALL: Self = Self {
        text: true,
        symbols: true,
    };
}
/// Compiled once per query; borrowed visitor items need not be materialized.
#[derive(Clone, Debug)]
pub struct Compiled {
    predicate: Predicate,
    needle: Option<Needle>,
}
impl Compiled {
    pub fn new(predicate: &Predicate) -> Result<Self> {
        predicate.validate()?;
        let needle = match &predicate.criterion {
            Criterion::Text { value, mode } => Needle::new(value, *mode),
            Criterion::WholeWord(value) => Needle::new(value, TextMatch::Contains),
            _ => None,
        };
        Ok(Self {
            predicate: predicate.clone(),
            needle,
        })
    }
    pub fn demand(&self) -> Demand {
        Demand {
            text: matches!(
                self.predicate.criterion,
                Criterion::Text { .. } | Criterion::WholeWord(_)
            ),
            symbols: matches!(self.predicate.criterion, Criterion::Symbol(_)),
        }
    }
    pub fn predicate(&self) -> &Predicate {
        &self.predicate
    }
    pub fn scan(&self) -> Scan<'_> {
        Scan {
            compiled: self,
            truth: Truth::No,
        }
    }
}
/// Scan only the requested facts. Finish only after a complete source
/// traversal (or a definitive positive witness); incomplete coverage is
/// Unknown, never a successful absence. Structural decode failures should
/// be returned as typed errors by the backend.
pub struct Scan<'a> {
    compiled: &'a Compiled,
    truth: Truth,
}
impl Scan<'_> {
    pub fn observe(
        &mut self,
        item: AnnotationRef<'_>,
        scratch: &mut String,
        cancel: Cancellation<'_>,
    ) -> Result<()> {
        cancel.check()?;
        let scope = match (self.compiled.predicate.scope, item.attachment) {
            (Scope::Any, _)
            | (Scope::Record, Attachment::Record)
            | (Scope::Initial, Attachment::Initial { .. }) => Truth::Yes,
            (Scope::MainlineMove, Attachment::Move { path, .. }) => {
                if path.is_empty() {
                    Truth::Yes
                } else {
                    Truth::No
                }
            }
            (Scope::VariationMove, Attachment::Move { path, .. }) => {
                if path.is_empty() {
                    Truth::No
                } else {
                    Truth::Yes
                }
            }
            (_, Attachment::Unknown)
            | (Scope::MainlineMove | Scope::VariationMove, Attachment::UnresolvedMove { .. }) => {
                Truth::Unknown
            }
            _ => Truth::No,
        };
        if scope == Truth::No {
            return Ok(());
        }
        let value = match (&self.compiled.predicate.criterion, item.value) {
            (Criterion::Any, _) => Truth::Yes,
            (_, Value::Opaque) => Truth::Unknown,
            (_, Value::OtherKnown) => Truth::No,
            (Criterion::Text { .. }, Value::Text(t)) => {
                scratch.clear();
                fold_into(t, scratch);
                if self
                    .compiled
                    .needle
                    .as_ref()
                    .expect("compiled text")
                    .matches_folded(scratch)
                {
                    Truth::Yes
                } else {
                    Truth::No
                }
            }
            (Criterion::WholeWord(_), Value::Text(t)) => {
                scratch.clear();
                fold_into(t, scratch);
                if self
                    .compiled
                    .needle
                    .as_ref()
                    .expect("compiled text")
                    .matches_whole_word_folded(scratch)
                {
                    Truth::Yes
                } else {
                    Truth::No
                }
            }
            (Criterion::WholeWord(_), Value::Kind(Kind::Text)) => Truth::Unknown,
            (Criterion::Text { .. }, Value::Kind(Kind::Text))
            | (Criterion::Symbol(_), Value::Kind(Kind::Symbol)) => Truth::Unknown,
            (Criterion::Symbol(n), Value::Symbol(m)) if *n == m => Truth::Yes,
            (Criterion::Symbol(n), Value::Symbols(v)) => {
                if v.contains(n) {
                    Truth::Yes
                } else {
                    Truth::No
                }
            }
            (Criterion::Kind(k), v) => {
                let kind = match v {
                    Value::Text(_) => Kind::Text,
                    Value::Symbol(_) | Value::Symbols(_) => Kind::Symbol,
                    Value::Kind(k) => k,
                    Value::Opaque | Value::OtherKnown => unreachable!(),
                };
                if *k == kind { Truth::Yes } else { Truth::No }
            }
            _ => Truth::No,
        };
        let both = if value == Truth::No {
            Truth::No
        } else if scope == Truth::Yes && value == Truth::Yes {
            Truth::Yes
        } else {
            Truth::Unknown
        };
        if both == Truth::Yes || self.truth == Truth::No {
            self.truth = both;
        }
        Ok(())
    }
    pub fn matched(&self) -> bool {
        self.truth == Truth::Yes
    }
    pub fn finish(self, complete: bool) -> Truth {
        if !complete && self.truth != Truth::Yes {
            Truth::Unknown
        } else {
            self.truth
        }
    }
}
/// A backend may borrow the native bytes and reuse its decoding scratch.
/// Visitors need not allocate an annotation vector or decode move bodies.
pub trait BorrowedAnnotations {
    fn visit_annotations(
        &self,
        demand: Demand,
        visit: impl FnMut(AnnotationRef<'_>) -> Result<()>,
        cancel: Cancellation<'_>,
    ) -> Result<bool>;
    fn evaluate(
        &self,
        predicate: &Compiled,
        scratch: &mut String,
        cancel: Cancellation<'_>,
    ) -> Result<Truth> {
        let mut scan = predicate.scan();
        let complete = self.visit_annotations(
            predicate.demand(),
            |item| scan.observe(item, scratch, cancel),
            cancel,
        )?;
        Ok(scan.finish(complete))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn pred(scope: Scope, criterion: Criterion) -> Compiled {
        Compiled::new(&Predicate { scope, criterion }).unwrap()
    }
    fn item<'a>(attachment: Attachment<'a>, value: Value<'a>) -> AnnotationRef<'a> {
        AnnotationRef {
            attachment,
            value,
            provenance: None,
        }
    }
    #[test]
    fn complete_absence_and_incomplete_source_are_distinct() {
        let p = pred(Scope::Any, Criterion::Any);
        assert_eq!(p.scan().finish(true), Truth::No);
        assert_eq!(p.scan().finish(false), Truth::Unknown);
        let mut scan = p.scan();
        scan.observe(
            item(Attachment::Unknown, Value::Opaque),
            &mut String::new(),
            Cancellation::default(),
        )
        .unwrap();
        assert_eq!(scan.finish(false), Truth::Yes);
    }
    #[test]
    fn unresolved_branch_and_opaque_kind_are_not_absence() {
        let p = pred(Scope::VariationMove, Criterion::Symbol(3));
        let mut scan = p.scan();
        scan.observe(
            item(
                Attachment::UnresolvedMove {
                    stored_index: 0,
                    placement: Placement::Unspecified,
                },
                Value::Symbol(3),
            ),
            &mut String::new(),
            Cancellation::default(),
        )
        .unwrap();
        assert_eq!(scan.finish(true), Truth::Unknown);
        let p = pred(Scope::Any, Criterion::Kind(Kind::Training));
        let mut scan = p.scan();
        scan.observe(
            item(Attachment::Record, Value::Opaque),
            &mut String::new(),
            Cancellation::default(),
        )
        .unwrap();
        assert_eq!(scan.finish(true), Truth::Unknown);
    }
    #[test]
    fn comments_are_separate_and_whole_word_is_canonical() {
        let p = pred(
            Scope::Any,
            Criterion::Text {
                value: "abcd".into(),
                mode: TextMatch::Contains,
            },
        );
        let mut scan = p.scan();
        let mut scratch = String::from("metadata");
        for t in ["ab", "cd"] {
            scan.observe(
                item(Attachment::Record, Value::Text(t)),
                &mut scratch,
                Cancellation::default(),
            )
            .unwrap();
        }
        assert_eq!(
            scan.finish(true),
            Truth::No,
            "must not concatenate comments or metadata"
        );
        let p = pred(Scope::Any, Criterion::WholeWord("cafe".into()));
        let mut scan = p.scan();
        scan.observe(
            item(Attachment::Record, Value::Text("caféteria")),
            &mut scratch,
            Cancellation::default(),
        )
        .unwrap();
        assert!(!scan.matched());
        scan.observe(
            item(Attachment::Record, Value::Text("Un café!")),
            &mut scratch,
            Cancellation::default(),
        )
        .unwrap();
        assert_eq!(scan.finish(true), Truth::Yes);
    }
    #[test]
    fn text_and_scope_use_same_folded_needle() {
        let p = pred(
            Scope::VariationMove,
            Criterion::Text {
                value: "cafe".into(),
                mode: TextMatch::Contains,
            },
        );
        let mut scan = p.scan();
        let mut scratch = String::new();
        scan.observe(
            item(Attachment::Record, Value::Text("café")),
            &mut scratch,
            Cancellation::default(),
        )
        .unwrap();
        assert!(!scan.matched());
        scan.observe(
            item(
                Attachment::Move {
                    path: &[0, 0],
                    ply: 1,
                    placement: Placement::After,
                },
                Value::Text("Un café"),
            ),
            &mut scratch,
            Cancellation::default(),
        )
        .unwrap();
        assert!(scan.matched());
    }
}
