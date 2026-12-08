//! Independent, deliberately slow reference replay. No backend indexes or storage code.
#![forbid(unsafe_code)]
use gigachess::{Board, Color, Move, Role, Square};
use plybyte_core::*;
use std::collections::BTreeMap;

fn known_rating(fact: Fact<u32>) -> Option<u32> {
    match fact {
        Fact::Value(n) if n != 0 => Some(n),
        _ => None,
    }
}
const COLORS: [Color; 2] = [Color::White, Color::Black];
const ROLES: [Role; 6] = [
    Role::Pawn,
    Role::Knight,
    Role::Bishop,
    Role::Rook,
    Role::Queen,
    Role::King,
];

fn legal_ep(b: &Board) -> Option<Square> {
    let ep = b.en_passant()?;
    b.legal_moves()
        .iter()
        .any(|m| m.to() == ep && b.piece_at(m.from()).is_some_and(|p| p.role == Role::Pawn))
        .then_some(ep)
}
pub fn exact(a: &Board, b: &Board) -> bool {
    a.turn() == b.turn()
        && a.is_chess960() == b.is_chess960()
        && a.castling_rights() == b.castling_rights()
        && (0..4).all(|i| {
            a.castling_rights() & (1 << i) == 0
                || a.castling_rook_square(i) == b.castling_rook_square(i)
        })
        && legal_ep(a) == legal_ep(b)
        && COLORS
            .iter()
            .all(|&c| ROLES.iter().all(|&r| a.piece_bb(c, r) == b.piece_bb(c, r)))
}
enum Matcher<'a> {
    Exact(Board),
    Partial(&'a [PieceMask], Option<u8>),
}
impl<'a> Matcher<'a> {
    fn new(p: &'a Position) -> Result<Self> {
        match p {
            Position::Exact(start) => Ok(Self::Exact(start.board()?)),
            Position::Partial { masks, turn } => {
                if turn.is_some_and(|t| t > 1)
                    || masks
                        .iter()
                        .any(|m| m.color > 1 || m.role > 5 || m.required & m.forbidden != 0)
                {
                    return Err(Error::Invalid("invalid partial position mask".into()));
                }
                Ok(Self::Partial(masks, *turn))
            }
        }
    }
    fn matches(&self, b: &Board) -> bool {
        match self {
            Self::Exact(a) => exact(a, b),
            Self::Partial(masks, turn) => {
                turn.is_none_or(|t| COLORS[t as usize] == b.turn())
                    && masks.iter().all(|m| {
                        let bb = b.piece_bb(COLORS[m.color as usize], ROLES[m.role as usize]);
                        bb & m.required == m.required && bb & m.forbidden == 0
                    })
            }
        }
    }
}

fn play(b: &mut Board, word: MoveWord) -> Result<()> {
    let m = Move::from_word(word);
    if m.is_null() {
        b.make_null_move_hashed()
            .map_err(|_| Error::Corrupt("illegal null move".into()))?;
    } else {
        // Membership in canonical legal move list also rejects malformed promotion bits.
        if !b.legal_moves().contains(&m) {
            return Err(Error::Corrupt(format!("illegal moves2 word {word:04x}")));
        }
        b.play(m)
            .map_err(|_| Error::Corrupt("illegal move".into()))?;
    }
    Ok(())
}
struct Replay<'a> {
    matcher: Matcher<'a>,
    id: GameId,
    scope: Scope,
    cancel: &'a Cancel,
    hits: Vec<Hit>,
}
impl Replay<'_> {
    fn line(&mut self, mut b: Board, line: &Line, root: u32, path: &[u32]) -> Result<()> {
        if path.len() > 256 {
            return Err(Error::Invalid(
                "variation depth exceeds oracle limit".into(),
            ));
        }
        let mut branches = Vec::new();
        for (i, node) in line.moves.iter().enumerate() {
            self.cancel.check()?;
            let ply = root
                .checked_add(u32::try_from(i).map_err(|_| Error::Invalid("ply overflow".into()))?)
                .ok_or_else(|| Error::Invalid("ply overflow".into()))?;
            if self.matcher.matches(&b) {
                self.hits.push(Hit {
                    game: self.id,
                    variation: path.to_vec(),
                    ply,
                    next: Some(node.word),
                });
            }
            if self.scope == Scope::AllVariations && !node.alternatives.is_empty() {
                branches.push((b, i, ply, &node.alternatives));
            }
            play(&mut b, node.word)?;
        }
        let ply = root
            .checked_add(
                u32::try_from(line.moves.len())
                    .map_err(|_| Error::Invalid("ply overflow".into()))?,
            )
            .ok_or_else(|| Error::Invalid("ply overflow".into()))?;
        self.cancel.check()?;
        if self.matcher.matches(&b) {
            self.hits.push(Hit {
                game: self.id,
                variation: path.to_vec(),
                ply,
                next: None,
            });
        }
        for (board, i, ply, alts) in branches {
            for (j, alt) in alts.iter().enumerate() {
                let mut p = path.to_vec();
                p.extend([i as u32, j as u32]);
                self.line(board, alt, ply, &p)?;
            }
        }
        Ok(())
    }
}
pub fn position_hits(game: &Game, q: &PositionQuery, cancel: &Cancel) -> Result<Vec<Hit>> {
    if game.line.moves.len() != game.header.mainline_plies as usize {
        return Err(Error::Corrupt("header ply count mismatch".into()));
    }
    let mut replay = Replay {
        matcher: Matcher::new(&q.position)?,
        id: game.header.id,
        scope: q.scope,
        cancel,
        hits: Vec::new(),
    };
    replay.line(game.start.board()?, &game.line, 0, &[])?;
    if q.occurrences == Occurrences::FirstPerGame {
        replay.hits.truncate(1);
    }
    Ok(replay.hits)
}

pub fn filter(h: &Header, f: &Filter) -> bool {
    match f {
        Filter::All => true,
        Filter::Text { field, mode, value } => {
            let v = value.to_lowercase();
            let matches = |s: Option<&str>| {
                s.is_some_and(|s| {
                    let s = s.to_lowercase();
                    match mode {
                        TextMatch::Exact => s == v,
                        TextMatch::Prefix => s.starts_with(&v),
                        TextMatch::Contains => s.contains(&v),
                    }
                })
            };
            let w = h.white.name.as_deref();
            let b = h.black.name.as_deref();
            match field {
                Field::White => matches(w),
                Field::Black => matches(b),
                Field::EitherPlayer => matches(w) || matches(b),
                Field::Event => matches(h.event.name.as_deref()),
                Field::Site => matches(h.site.name.as_deref()),
                Field::Eco => matches(h.eco.as_deref()),
            }
        }
        Filter::Year { min, max } => h.date.year_opt().is_some_and(|y| y >= *min && y <= *max),
        Filter::EloBoth { min, max } => [h.white_elo, h.black_elo]
            .iter()
            .all(|r| matches!(r, Fact::Value(n) if *n != 0 && *n >= u32::from(*min) && *n <= u32::from(*max))),
        Filter::Result(r) => h.result == *r,
        Filter::And(fs) => fs.iter().all(|f| filter(h, f)),
        Filter::Or(fs) => fs.iter().any(|f| filter(h, f)),
        Filter::Not(f) => !filter(h, f),
    }
}
fn descending<T: Ord>(v: Option<T>) -> (bool, Option<std::cmp::Reverse<T>>) {
    (v.is_none(), v.map(std::cmp::Reverse))
}
pub fn query(games: &[Game], q: &Query, cancel: &Cancel) -> Result<Vec<Row>> {
    cancel.check()?;
    if let Some(p) = &q.position {
        Matcher::new(&p.position)?;
    }
    let mut rows = Vec::new();
    for g in games {
        cancel.check()?;
        if !filter(&g.header, &q.filter) {
            continue;
        }
        let hits = if let Some(p) = &q.position {
            let hits = position_hits(g, p, cancel)?;
            if hits.is_empty() {
                continue;
            }
            hits
        } else {
            Vec::new()
        };
        rows.push(Row {
            header: g.header.clone(),
            hits,
        });
    }
    rows.sort_by(|a, b| {
        let a = &a.header;
        let b = &b.header;
        (match q.sort {
            Sort::Id => std::cmp::Ordering::Equal,
            Sort::YearAscending => (a.date.year_opt().is_none(), a.date.year_opt())
                .cmp(&(b.date.year_opt().is_none(), b.date.year_opt())),
            Sort::YearDescending => {
                descending(a.date.year_opt()).cmp(&descending(b.date.year_opt()))
            }
            Sort::WhiteEloDescending => {
                descending(known_rating(a.white_elo)).cmp(&descending(known_rating(b.white_elo)))
            }
        })
        .then(a.id.cmp(&b.id))
    });
    cancel.check()?;
    Ok(rows)
}
pub fn aggregate(rows: &[Row]) -> BTreeMap<Option<MoveWord>, OpeningStats> {
    let mut stats = BTreeMap::<Option<MoveWord>, OpeningStats>::new();
    for row in rows {
        for hit in &row.hits {
            let s = stats.entry(hit.next).or_default();
            s.count += 1;
            match row.header.result {
                Fact::Value(Score::WhiteWin) => s.white_wins += 1,
                Fact::Value(Score::BlackWin) => s.black_wins += 1,
                Fact::Value(Score::Draw) => s.draws += 1,
                Fact::Value(Score::Unfinished) => s.unfinished += 1,
                _ => s.unknown += 1,
            }
            for rating in [row.header.white_elo, row.header.black_elo]
                .into_iter()
                .filter_map(known_rating)
            {
                s.rating_sum += u64::from(rating);
                s.rating_count += 1;
            }
        }
    }
    stats
}
/// Adapter-independent exact query, pagination, header/body and opening checks.
pub fn assert_snapshot(
    snapshot: &dyn StorageSnapshot,
    games: &[Game],
    q: &Query,
    page_size: u32,
) -> Result<()> {
    if page_size == 0 {
        return Err(Error::Invalid("page size zero".into()));
    }
    let cancel = Cancel::default();
    let expected = query(games, q, &cancel)?;
    let mut after = None;
    let mut actual = Vec::new();
    loop {
        let page = snapshot.query(
            q,
            &PageRequest {
                limit: page_size,
                after: after.clone(),
                exact_total: true,
            },
            &cancel,
        )?;
        if page.exact_total != Some(expected.len() as u64) || page.rows.len() > page_size as usize {
            return Err(Error::Corrupt(
                "count or page size differs from oracle".into(),
            ));
        }
        if page.next.is_some() && (page.rows.is_empty() || page.next == after) {
            return Err(Error::Corrupt("cursor does not advance".into()));
        }
        actual.extend(page.rows);
        after = page.next;
        if actual.len() > expected.len() {
            return Err(Error::Corrupt("duplicate or unexpected rows".into()));
        }
        if after.is_none() {
            break;
        }
    }
    if actual != expected {
        return Err(Error::Corrupt("ordered rows differ from oracle".into()));
    }
    for g in games {
        if snapshot.header(g.header.id)? != g.header || snapshot.game(g.header.id, &cancel)? != *g {
            return Err(Error::Corrupt("record differs".into()));
        }
    }
    if q.position.is_some() && snapshot.aggregate(q, &cancel)? != aggregate(&expected) {
        return Err(Error::Corrupt("opening stats differ".into()));
    }
    Ok(())
}
/// Small original fixture, no external data. Repeat initial position and alternate first move.
pub fn sample_game() -> Game {
    fn node(from: &str, to: &str) -> Node {
        Node {
            word: Move::quiet(
                Square::from_alg(from).unwrap(),
                Square::from_alg(to).unwrap(),
            )
            .word(),
            annotation: Annotation {
                before: vec![],
                after: vec![],
                nags: vec![],
            },
            alternatives: vec![],
        }
    }
    let mut first = node("g1", "f3");
    first.alternatives.push(Line {
        initial_comments: vec!["Alternative".into()],
        moves: vec![node("e2", "e4")],
    });
    Game {
        header: Header {
            id: GameId(1),
            white: Entity {
                id: None,
                name: Some("Åsa".into()),
            },
            black: Entity::default(),
            event: Entity::default(),
            site: Entity::default(),
            date: PartialDate::default(),
            white_elo: Fact::Value(2400),
            black_elo: Fact::Missing,
            result: Fact::Value(Score::Draw),
            eco: None,
            round: None,
            tags: BTreeMap::new(),
            mainline_plies: 4,
        },
        start: Start::Standard,
        line: Line {
            initial_comments: vec![],
            moves: vec![first, node("g8", "f6"), node("f3", "g1"), node("f6", "g8")],
        },
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn q(scope: Scope) -> PositionQuery {
        PositionQuery {
            position: Position::Exact(Start::Standard),
            scope,
            occurrences: Occurrences::All,
        }
    }
    #[test]
    fn repeated_and_variation() {
        let g = sample_game();
        let h = position_hits(&g, &q(Scope::AllVariations), &Cancel::default()).unwrap();
        assert_eq!(h.len(), 3);
        assert_eq!(h[1].ply, 4);
        assert_eq!(h[1].next, None);
        assert_eq!(h[2].variation, vec![0, 0]);
    }
    #[test]
    fn deterministic_json() {
        let g = sample_game();
        let bytes = serde_json::to_vec(&g).unwrap();
        let copy: Game = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(g, copy);
        assert_eq!(bytes, serde_json::to_vec(&copy).unwrap());
    }
    #[test]
    fn invalid_move_and_cancel() {
        let mut g = sample_game();
        g.line.moves[0].word = 0x9000;
        assert!(matches!(
            position_hits(&g, &q(Scope::Mainline), &Cancel::default()),
            Err(Error::Corrupt(_))
        ));
        let c = Cancel::default();
        c.cancel();
        assert_eq!(
            position_hits(&g, &q(Scope::Mainline), &c),
            Err(Error::Cancelled)
        );
    }
    #[test]
    fn board96() {
        let b = Board::startpos();
        let copy = Start::Board96(b.to_board96().unwrap().to_vec())
            .board()
            .unwrap();
        assert!(exact(&b, &copy));
        assert!(Start::Board96(vec![0; 95]).board().is_err());
    }
    #[test]
    fn unknown_rating_and_unicode() {
        let g = sample_game();
        assert!(filter(
            &g.header,
            &Filter::Text {
                field: Field::White,
                mode: TextMatch::Exact,
                value: "åSA".into()
            }
        ));
        assert!(!filter(&g.header, &Filter::EloBoth { min: 0, max: 3000 }));
    }
    #[test]
    fn promotions_and_ep() {
        let b = gigachess::fen::parse_fen("4k3/P7/8/8/8/8/8/4K3 w - - 0 1").unwrap();
        for r in [Role::Knight, Role::Bishop, Role::Rook, Role::Queen] {
            let mut c = b;
            play(
                &mut c,
                Move::new(
                    Square::from_alg("a7").unwrap(),
                    Square::from_alg("a8").unwrap(),
                    Some(r),
                )
                .word(),
            )
            .unwrap();
        }
        let a = gigachess::fen::parse_fen("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1").unwrap();
        let b = gigachess::fen::parse_fen("4k3/8/8/3pP3/8/8/8/4K3 w - - 8 9").unwrap();
        assert!(!exact(&a, &b));
    }
}

pub mod lifecycle;

pub mod memory;

pub mod canonical;

pub mod suite;

pub mod fixtures;

pub mod workload;
