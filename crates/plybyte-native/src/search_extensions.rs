//! Internal qualification primitives. Not a stable public query grammar.
//! Existing shared query/position types remain authoritative.
use chessdb_core_poc::query::{ExactPosition, Fact, Snapshot, Truth};
use gigachess::{Board, Color, Role};
use plybyte_core::{Cancel, Error, Result};
use std::collections::{BTreeMap, BTreeSet};
pub mod temporal_support;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct AnnotationPresence {
    pub text: bool,
    pub symbols: bool,
    pub variations: bool,
}
/// Explicit logical storage provenance: the native record can prove what it
/// contains, but absence of unrepresented imported fields is not source absence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnnotationFacts {
    pub stored: Fact<AnnotationPresence>,
    pub source_complete: bool,
    pub medals: Fact<u16>,
}
impl AnnotationFacts {
    /// Stored logical data and the original source are separate domains.
    pub fn stored_text_truth(self) -> Truth {
        match self.stored {
            Fact::Value(p) => Truth::known(p.text),
            _ => Truth::Unknown,
        }
    }
    /// Until provenance is established, neither a positive nor a negative
    /// stored result is evidence of the original source (edits may differ).
    pub fn source_text_truth(self) -> Truth {
        if self.source_complete {
            self.stored_text_truth()
        } else {
            Truth::Unknown
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnotationItem<'a> {
    InitialText(&'a str),
    Before(&'a str),
    After(&'a str),
    Symbol(u16),
}
/// Stream the existing bincode-varint annotation column. Borrow all text,
/// bound path and counts before loops, and check full structural validity.
/// Callbacks are provisional until the function returns Ok; do not commit
/// a query answer on a partially decoded stream.
pub(crate) fn annotations(
    mut bytes: &[u8],
    lengths: &BTreeMap<Vec<u32>, usize>,
    c: &Cancel,
    mut visit: impl FnMut(&[u32], Option<u32>, AnnotationItem<'_>) -> Result<()>,
) -> Result<AnnotationPresence> {
    fn take<'a>(b: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
        if n > b.len() {
            return Err(Error::Corrupt("annotation truncated".into()));
        }
        let (v, rest) = b.split_at(n);
        *b = rest;
        Ok(v)
    }
    fn var(b: &mut &[u8]) -> Result<u64> {
        let v = take(b, 1)?[0];
        Ok(match v {
            0..=250 => u64::from(v),
            251 => u64::from(u16::from_le_bytes(take(b, 2)?.try_into().unwrap())),
            252 => u64::from(u32::from_le_bytes(take(b, 4)?.try_into().unwrap())),
            253 => u64::from_le_bytes(take(b, 8)?.try_into().unwrap()),
            _ => return Err(Error::Corrupt("annotation integer".into())),
        })
    }
    fn count(b: &mut &[u8]) -> Result<usize> {
        let n = usize::try_from(var(b)?).map_err(|_| Error::Corrupt("annotation count".into()))?;
        if n > b.len() {
            return Err(Error::Corrupt("annotation count".into()));
        }
        Ok(n)
    }
    fn index(b: &mut &[u8]) -> Result<u32> {
        u32::try_from(var(b)?).map_err(|_| Error::Corrupt("annotation index".into()))
    }
    fn text<'a>(b: &mut &'a [u8]) -> Result<&'a str> {
        let n = count(b)?;
        std::str::from_utf8(take(b, n)?).map_err(|_| Error::Corrupt("annotation UTF8".into()))
    }
    let mut facts = AnnotationPresence {
        variations: lengths.len() > 1,
        ..Default::default()
    };
    let n = count(&mut bytes)?;
    let mut prev = Vec::new();
    let mut path = Vec::new();
    for entry in 0..n {
        c.check()?;
        let depth = count(&mut bytes)?;
        if depth > 256 || depth % 2 != 0 {
            return Err(Error::Corrupt("annotation path depth".into()));
        }
        path.clear();
        for _ in 0..depth {
            path.push(index(&mut bytes)?);
        }
        if entry != 0 && prev >= path {
            return Err(Error::Corrupt("annotation path order".into()));
        }
        let plies = *lengths
            .get(&path)
            .ok_or_else(|| Error::Corrupt("annotation path".into()))?;
        prev.clone_from(&path);
        for _ in 0..count(&mut bytes)? {
            c.check()?;
            let s = text(&mut bytes)?;
            facts.text = true;
            visit(&path, None, AnnotationItem::InitialText(s))?;
        }
        let mut last = None;
        for _ in 0..count(&mut bytes)? {
            c.check()?;
            let i = index(&mut bytes)?;
            if i as usize >= plies || last.is_some_and(|p| p >= i) {
                return Err(Error::Corrupt("annotation node".into()));
            }
            last = Some(i);
            for _ in 0..count(&mut bytes)? {
                c.check()?;
                facts.text = true;
                visit(&path, Some(i), AnnotationItem::Before(text(&mut bytes)?))?;
            }
            for _ in 0..count(&mut bytes)? {
                c.check()?;
                facts.text = true;
                visit(&path, Some(i), AnnotationItem::After(text(&mut bytes)?))?;
            }
            for _ in 0..count(&mut bytes)? {
                c.check()?;
                let v = u16::try_from(var(&mut bytes)?)
                    .map_err(|_| Error::Corrupt("annotation symbol".into()))?;
                facts.symbols = true;
                visit(&path, Some(i), AnnotationItem::Symbol(v))?;
            }
        }
    }
    if !bytes.is_empty() {
        return Err(Error::Corrupt("annotation trailing bytes".into()));
    }
    c.check()?;
    Ok(facts)
}

/// Qualification-level move facts. Canonical moves2 castling uses a
/// king-to-own-rook edge. The caller explicitly chooses whether a future
/// square mask denotes the encoded edge or actual final king square.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoveFacts {
    pub mover: Option<(Color, Role)>,
    pub from: Option<u8>,
    pub to: Option<u8>,
    pub captured: Option<Role>,
    pub promotion: Option<Role>,
    pub castle: bool,
}
pub fn move_facts(before: &Board, word: u16, after: &Board) -> Result<MoveFacts> {
    use gigachess::Move;
    let m = Move::from_word(word);
    if m.is_null() {
        return Ok(MoveFacts {
            mover: None,
            from: None,
            to: None,
            captured: None,
            promotion: None,
            castle: false,
        });
    }
    let from = m.from();
    let to = m.to();
    let piece = before
        .piece_at(from)
        .ok_or_else(|| Error::Corrupt("event source".into()))?;
    if piece.color != before.turn() {
        return Err(Error::Corrupt("event mover".into()));
    }
    let enemy = piece.color.other();
    let captured = before.occ_color(enemy) & !after.occ_color(enemy);
    if captured.count_ones() > 1 {
        return Err(Error::Corrupt("event capture".into()));
    }
    let capture = if captured == 0 {
        None
    } else {
        Some(
            before
                .piece_at(gigachess::Square(captured.trailing_zeros() as u8))
                .ok_or_else(|| Error::Corrupt("event capture square".into()))?
                .role,
        )
    };
    let castle = piece.role == Role::King
        && before
            .piece_at(to)
            .is_some_and(|p| p.color == piece.color && p.role == Role::Rook);
    Ok(MoveFacts {
        mover: Some((piece.color, piece.role)),
        from: Some(from.0),
        to: Some(to.0),
        captured: capture,
        promotion: m.promotion(),
        castle,
    })
}
impl MoveFacts {
    /// Color/vertical mirroring (a1 -> a8), separate from file mirror.
    pub fn colour_mirror(self) -> Self {
        Self {
            mover: self.mover.map(|(c, r)| (c.other(), r)),
            from: self.from.map(|s| s ^ 56),
            to: self.to.map(|s| s ^ 56),
            ..self
        }
    }
}
/// Direct geometric attack count, not legal-move count or a proprietary
/// classifier. No check cache, x-rays or pin analysis required.
pub fn direct_counts(b: &Board, sq: u8, by: Color) -> Result<[u8; 6]> {
    if sq >= 64 {
        return Err(Error::Invalid("attack square".into()));
    }
    let a = b.attackers_to(sq, by, b.occupied());
    Ok([
        Role::Pawn,
        Role::Knight,
        Role::Bishop,
        Role::Rook,
        Role::Queen,
        Role::King,
    ]
    .map(|r| (a & b.piece_bb(by, r)).count_ones() as u8))
}

/// Fixed step masks supplied by a caller's compiled move-event predicates.
/// A distinct witness requires one different ply per step. Augmenting-path
/// matching uses O(window+steps) storage, with a 16-step / 256-ply ceiling.
/// No semantics for future tactics are implied by this kernel.
pub fn distinct_witnesses(masks: &[u16], steps: u8, c: &Cancel) -> Result<Option<Vec<usize>>> {
    if steps == 0 || steps > 16 || masks.len() > 256 {
        return Err(Error::Invalid("temporal resource limit".into()));
    }
    fn augment(
        step: usize,
        masks: &[u16],
        owner: &mut [Option<usize>],
        seen: &mut [bool],
        c: &Cancel,
    ) -> Result<bool> {
        c.check()?;
        for (i, &m) in masks.iter().enumerate() {
            if seen[i] || m & (1 << step) == 0 {
                continue;
            }
            seen[i] = true;
            if owner[i].is_none() || augment(owner[i].unwrap(), masks, owner, seen, c)? {
                owner[i] = Some(step);
                return Ok(true);
            }
        }
        Ok(false)
    }
    c.check()?;
    let required = if steps == 16 {
        u16::MAX
    } else {
        (1u16 << steps) - 1
    };
    if masks.len() < usize::from(steps)
        || masks.iter().fold(0u16, |acc, &m| acc | m) & required != required
    {
        return Ok(None);
    }
    let mut owner = [None; 256];
    let mut seen = [false; 256];
    for step in 0..usize::from(steps) {
        seen.fill(false);
        if !augment(step, masks, &mut owner, &mut seen, c)? {
            return Ok(None);
        }
    }
    let mut result = vec![0; usize::from(steps)];
    for (i, s) in owner.into_iter().take(masks.len()).enumerate() {
        if let Some(s) = s {
            result[s] = i;
        }
    }
    Ok(Some(result))
}
/// Greedy earliest ordered subsequence inside an already bounded window;
/// contiguous matching is a different operation.
pub fn ordered_witnesses(
    masks: &[u16],
    steps: u8,
    contiguous: bool,
    c: &Cancel,
) -> Result<Option<Vec<usize>>> {
    if steps == 0 || steps > 16 || masks.len() > 256 {
        return Err(Error::Invalid("temporal resource limit".into()));
    }
    c.check()?;
    let n = usize::from(steps);
    if contiguous {
        for (i, w) in masks.windows(n).enumerate() {
            c.check()?;
            if w.iter().enumerate().all(|(j, m)| m & (1 << j) != 0) {
                return Ok(Some((i..i + n).collect()));
            }
        }
        return Ok(None);
    }
    let mut result = [0usize; 16];
    let mut matched = 0usize;
    for (i, m) in masks.iter().enumerate() {
        c.check()?;
        if m & (1 << matched) != 0 {
            result[matched] = i;
            matched += 1;
            if matched == n {
                return Ok(Some(result[..n].to_vec()));
            }
        }
    }
    Ok(None)
}

/// Snapshot-bound exact set for explicit eligible nodes. No Polyglot hash,
/// no implicit root eligibility, no opening aggregate generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RepertoirePolicy {
    pub scope: plybyte_core::records::RecordScope,
    pub include_variations: bool,
    pub min_ply: u32,
    pub max_ply: u32,
}
pub struct Repertoire {
    snapshot: Snapshot,
    policy: RepertoirePolicy,
    limit: usize,
    nodes: BTreeSet<[u8; 104]>,
}
impl Repertoire {
    pub fn new(snapshot: Snapshot, policy: RepertoirePolicy, limit: usize) -> Result<Self> {
        if policy.min_ply == 0 || policy.min_ply > policy.max_ply || limit == 0 || limit > 1_000_000
        {
            return Err(Error::Invalid("repertoire eligibility/limit".into()));
        }
        Ok(Self {
            snapshot,
            policy,
            limit,
            nodes: BTreeSet::new(),
        })
    }
    pub fn policy(&self) -> RepertoirePolicy {
        self.policy
    }
    pub fn snapshot(&self) -> Snapshot {
        self.snapshot
    }
    /// The caller must select the repertoire's record kinds and branch scope.
    pub fn insert(&mut self, source: Snapshot, ply: u32, position: &ExactPosition) -> Result<()> {
        if self.snapshot != source {
            return Err(Error::StaleCursor);
        }
        if ply < self.policy.min_ply || ply > self.policy.max_ply {
            return Ok(());
        }
        let key = position.key();
        if self.nodes.len() >= self.limit && !self.nodes.contains(&key) {
            return Err(Error::Invalid("repertoire node limit".into()));
        }
        self.nodes.insert(key);
        Ok(())
    }
    pub fn contains(
        &self,
        source: Snapshot,
        target_ply: u32,
        position: &ExactPosition,
    ) -> Result<bool> {
        if self.snapshot != source {
            return Err(Error::StaleCursor);
        }
        Ok(target_ply > 0 && self.nodes.contains(&position.key()))
    }
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bincode::Options;
    use plybyte_core::Annotation;

    #[test]
    fn annotation_codec_bounds_and_corruption() {
        let f = AnnotationFacts {
            stored: Fact::Value(AnnotationPresence::default()),
            source_complete: false,
            medals: Fact::Unsupported,
        };
        assert_eq!(f.source_text_truth().negate(), Truth::Unknown);
        assert_eq!(f.stored_text_truth().negate(), Truth::Yes);
        let edited = AnnotationFacts {
            stored: Fact::Value(AnnotationPresence {
                text: true,
                ..Default::default()
            }),
            ..f
        };
        assert_eq!(edited.stored_text_truth(), Truth::Yes);
        assert_eq!(edited.source_text_truth(), Truth::Unknown);
        assert_eq!(
            AnnotationFacts {
                source_complete: true,
                ..f
            }
            .source_text_truth()
            .negate(),
            Truth::Yes
        );
        let v = vec![(
            vec![0u32, 0],
            vec!["initial".to_string()],
            vec![(
                0u32,
                Annotation {
                    before: vec!["before".into()],
                    after: vec!["♞".repeat(100)],
                    nags: vec![1, 256, 65535],
                },
            )],
        )];
        let bytes = bincode::DefaultOptions::new()
            .with_varint_encoding()
            .serialize(&v)
            .unwrap();
        let lengths = BTreeMap::from([(vec![], 1), (vec![0, 0], 1)]);
        let c = Cancel::default();
        let mut count = 0;
        let facts = annotations(&bytes, &lengths, &c, |p, i, _| {
            assert_eq!(p, &[0, 0]);
            assert!(i.is_none() || i == Some(0));
            count += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(count, 6);
        assert_eq!(
            facts,
            AnnotationPresence {
                text: true,
                symbols: true,
                variations: true
            }
        );
        for n in 0..bytes.len() {
            assert!(annotations(&bytes[..n], &lengths, &c, |_, _, _| Ok(())).is_err());
        }
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert!(annotations(&trailing, &lengths, &c, |_, _, _| Ok(())).is_err());
        assert!(annotations(&bytes, &BTreeMap::from([(vec![], 1)]), &c, |_, _, _| Ok(())).is_err());
        let cancelled = Cancel::default();
        cancelled.cancel();
        assert!(matches!(
            annotations(&bytes, &lengths, &cancelled, |_, _, _| Ok(())),
            Err(Error::Cancelled)
        ));
    }
    fn dp(masks: &[u16], steps: u8) -> bool {
        let n = 1usize << steps;
        let mut seen = vec![false; n];
        seen[0] = true;
        for &m in masks {
            // Descending subsets prevents reusing the same ply.
            for state in (0..n).rev() {
                if !seen[state] {
                    continue;
                }
                for j in 0..steps {
                    let bit = 1usize << j;
                    if usize::from(m) & bit != 0 && state & bit == 0 {
                        seen[state | bit] = true;
                    }
                }
            }
        }
        seen[n - 1]
    }
    #[test]
    fn distinct_kernel_exhaustive_small_and_ordered() {
        let c = Cancel::default();
        for code in 0..8usize.pow(5) {
            let mut v = code;
            let masks = std::array::from_fn::<_, 5, _>(|_| {
                let a = (v % 8) as u16;
                v /= 8;
                a
            });
            let actual = distinct_witnesses(&masks, 3, &c).unwrap();
            assert_eq!(actual.is_some(), dp(&masks, 3));
            if let Some(w) = actual {
                assert_eq!(w.iter().copied().collect::<BTreeSet<_>>().len(), 3);
                for (j, i) in w.into_iter().enumerate() {
                    assert_ne!(masks[i] & (1 << j), 0);
                }
            }
        }
        assert_eq!(
            ordered_witnesses(&[1, 0, 2, 4], 3, false, &c).unwrap(),
            Some(vec![0, 2, 3])
        );
        assert_eq!(ordered_witnesses(&[1, 0, 2, 4], 3, true, &c).unwrap(), None);
        assert_eq!(ordered_witnesses(&[7], 3, false, &c).unwrap(), None);
        c.cancel();
        assert!(matches!(
            distinct_witnesses(&[1, 2, 4], 3, &c),
            Err(Error::Cancelled)
        ));
    }
    #[test]
    fn exact_repertoire_excludes_root_and_binds_snapshot() {
        let source = Snapshot {
            source: [1; 16],
            generation: 7,
        };
        let mut r = Repertoire::new(
            source,
            RepertoirePolicy {
                scope: plybyte_core::records::RecordScope::Games,
                include_variations: false,
                min_ply: 1,
                max_ply: 12,
            },
            8,
        )
        .unwrap();
        let root = ExactPosition::from_board(&Board::startpos());
        r.insert(source, 0, &root).unwrap();
        assert!(r.is_empty());
        let p = ExactPosition::from_board(
            &gigachess::fen::parse_fen("4k3/8/8/8/8/8/4P3/4K3 w - - 0 3").unwrap(),
        );
        r.insert(source, 4, &p).unwrap();
        assert!(!r.contains(source, 0, &p).unwrap());
        assert!(r.contains(source, 5, &p).unwrap());
        assert!(!r.contains(source, 5, &root).unwrap());
        assert!(matches!(
            r.contains(
                Snapshot {
                    generation: 8,
                    ..source
                },
                5,
                &p
            ),
            Err(Error::StaleCursor)
        ));
        r.insert(source, 20, &root).unwrap();
        assert_eq!(r.len(), 1);
    }
    #[test]
    fn move_facts_capture_promotion_and_mirror() {
        use gigachess::san::san_to_move;
        let b = gigachess::fen::parse_fen("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 10").unwrap();
        let m = san_to_move(&b, "exd6").unwrap();
        let mut next = b;
        next.play_checkered(m).unwrap();
        let facts = move_facts(&b, m.word(), &next).unwrap();
        assert_eq!(facts.captured, Some(Role::Pawn));
        assert_eq!(facts.mover, Some((Color::White, Role::Pawn)));
        assert_eq!(
            facts.colour_mirror().mover,
            Some((Color::Black, Role::Pawn))
        );
        assert_eq!(facts.colour_mirror().colour_mirror(), facts);
        let b = gigachess::fen::parse_fen("4k3/P7/8/8/8/8/8/4K3 w - - 0 1").unwrap();
        let m = san_to_move(&b, "a8=N").unwrap();
        let mut next = b;
        next.play_checkered(m).unwrap();
        assert_eq!(
            move_facts(&b, m.word(), &next).unwrap().promotion,
            Some(Role::Knight)
        );
    }
    #[test]
    fn repertoire_transposition_and_exact_ep_identity() {
        let mut a = Board::startpos();
        let mut b = Board::startpos();
        gigachess::san::play_san(&mut a, &["Nf3", "Nf6", "g3", "g6"]).unwrap();
        gigachess::san::play_san(&mut b, &["g3", "g6", "Nf3", "Nf6"]).unwrap();
        assert_eq!(ExactPosition::from_board(&a), ExactPosition::from_board(&b));
        let ep = gigachess::fen::parse_fen("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 10").unwrap();
        let no_ep = gigachess::fen::parse_fen("4k3/8/8/3pP3/8/8/8/4K3 w - - 0 10").unwrap();
        assert_ne!(
            ExactPosition::from_board(&ep),
            ExactPosition::from_board(&no_ep)
        );
    }
    #[test]
    fn direct_attack_counts_use_real_occupancy() {
        let b = gigachess::fen::parse_fen("4k3/8/8/8/3p4/8/3R4/4K3 w - - 0 1").unwrap();
        assert_eq!(
            direct_counts(&b, 27, Color::White).unwrap(),
            [0, 0, 0, 1, 0, 0]
        );
        assert_eq!(direct_counts(&b, 43, Color::White).unwrap(), [0; 6]);
    }
}
