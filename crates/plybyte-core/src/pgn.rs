//! Bounded PGN reader for interchange and conformance, not a storage encoding.
//! All chess interpretation is delegated to GigaChess.
use crate::*;
use gigachess::{san::san_to_move, Board, Move};
use std::io::BufRead;

const MAX_TOKEN: usize = 1 << 20;
const MAX_RECORD_BYTES: usize = 32 << 20;
const MAX_DEPTH: usize = 128;

#[derive(Debug, PartialEq, Eq)]
enum Token {
    Tag(String, String),
    Comment(String),
    Open,
    Close,
    Nag(u16),
    Word(String),
}

struct Lexer<R> {
    input: R,
    bytes: usize,
    cancel: Cancel,
    pending: Option<Token>,
}
impl<R: BufRead> Lexer<R> {
    fn peek(&mut self) -> Result<Option<u8>> {
        self.input
            .fill_buf()
            .map(|b| b.first().copied())
            .map_err(|e| Error::Io(e.to_string()))
    }
    fn byte(&mut self) -> Result<Option<u8>> {
        let b = self.peek()?;
        if b.is_some() {
            self.input.consume(1);
            self.bytes += 1;
            if self.bytes > MAX_RECORD_BYTES {
                return Err(Error::Invalid("PGN record exceeds byte limit".into()));
            }
            if self.bytes.is_multiple_of(4096) {
                self.cancel.check()?;
            }
        }
        Ok(b)
    }
    fn whitespace(&mut self) -> Result<()> {
        while self.peek()?.is_some_and(|b| b.is_ascii_whitespace()) {
            self.byte()?;
        }
        Ok(())
    }
    fn text(v: Vec<u8>) -> Result<String> {
        String::from_utf8(v).map_err(|_| Error::Invalid("PGN is not UTF-8".into()))
    }
    fn push(v: &mut Vec<u8>, b: u8) -> Result<()> {
        if v.len() >= MAX_TOKEN {
            return Err(Error::Invalid("PGN token exceeds byte limit".into()));
        }
        v.push(b);
        Ok(())
    }
    fn until(&mut self, stop: u8) -> Result<String> {
        let mut v = Vec::new();
        loop {
            match self.byte()? {
                Some(b) if b == stop => break,
                Some(b) => Self::push(&mut v, b)?,
                None => return Err(Error::Invalid("unterminated PGN token".into())),
            }
        }
        Self::text(v)
    }
    fn tag(&mut self) -> Result<Token> {
        self.whitespace()?;
        let mut key = Vec::new();
        while let Some(b) = self.peek()? {
            if !(b.is_ascii_alphanumeric() || b == b'_') {
                break;
            }
            self.byte()?;
            Self::push(&mut key, b)?;
        }
        if key.is_empty() {
            return Err(Error::Invalid("empty PGN tag".into()));
        }
        self.whitespace()?;
        if self.byte()? != Some(b'"') {
            return Err(Error::Invalid("expected tag quote".into()));
        }
        let mut value = Vec::new();
        loop {
            match self.byte()? {
                Some(b'"') => break,
                Some(b'\\') => match self.byte()? {
                    Some(b @ (b'\\' | b'"')) => Self::push(&mut value, b)?,
                    _ => return Err(Error::Invalid("invalid PGN tag escape".into())),
                },
                Some(b'\n' | b'\r') | None => {
                    return Err(Error::Invalid("unterminated PGN tag".into()))
                }
                Some(b) => Self::push(&mut value, b)?,
            }
        }
        self.whitespace()?;
        if self.byte()? != Some(b']') {
            return Err(Error::Invalid("expected closing tag bracket".into()));
        }
        Ok(Token::Tag(Self::text(key)?, Self::text(value)?))
    }
    fn next(&mut self) -> Result<Option<Token>> {
        if let Some(t) = self.pending.take() {
            return Ok(Some(t));
        }
        self.whitespace()?;
        self.cancel.check()?;
        let Some(b) = self.byte()? else {
            return Ok(None);
        };
        let token = match b {
            b'[' => self.tag()?,
            b'(' => Token::Open,
            b')' => Token::Close,
            b'{' => Token::Comment(self.until(b'}')?),
            b';' => {
                let mut v = Vec::new();
                while let Some(b) = self.byte()? {
                    if b == b'\n' {
                        break;
                    }
                    Self::push(&mut v, b)?;
                }
                if v.last() == Some(&b'\r') {
                    v.pop();
                }
                Token::Comment(Self::text(v)?)
            }
            b'$' => {
                let mut v = Vec::new();
                while self.peek()?.is_some_and(|b| b.is_ascii_digit()) {
                    Self::push(&mut v, self.byte()?.unwrap())?;
                }
                Token::Nag(
                    Self::text(v)?
                        .parse()
                        .map_err(|_| Error::Invalid("invalid NAG".into()))?,
                )
            }
            b']' | b'}' => return Err(Error::Invalid("unmatched PGN delimiter".into())),
            b => {
                let mut v = vec![b];
                while let Some(n) = self.peek()? {
                    if n.is_ascii_whitespace() || b"[](){};$".contains(&n) {
                        break;
                    }
                    Self::push(&mut v, self.byte()?.unwrap())?;
                }
                Token::Word(Self::text(v)?)
            }
        };
        Ok(Some(token))
    }
}
fn invalid(s: &str) -> Error {
    Error::Invalid(s.into())
}
fn result(s: &str) -> Option<Fact<Score>> {
    match s {
        "1-0" => Some(Fact::Value(Score::WhiteWin)),
        "0-1" => Some(Fact::Value(Score::BlackWin)),
        "1/2-1/2" => Some(Fact::Value(Score::Draw)),
        "*" => Some(Fact::Missing),
        _ => None,
    }
}
// Validate explicitly supplied indicators against the branch-local native board.
fn numbered<'a>(s: &'a str, board: &Board) -> Result<(bool, &'a str)> {
    let n = s.bytes().take_while(u8::is_ascii_digit).count();
    if n == 0 || s.as_bytes().get(n) != Some(&b'.') {
        return Ok((false, s));
    }
    let rest = &s[n..];
    let dots = rest.bytes().take_while(|&b| b == b'.').count();
    let expected_dots = if board.turn() == gigachess::Color::White {
        1
    } else {
        3
    };
    let number = s[..n]
        .parse::<u32>()
        .map_err(|_| invalid("invalid PGN move number"))?;
    if number != u32::from(board.fullmove_number()) || dots != expected_dots {
        return Err(Error::Invalid(format!(
            "PGN move indicator {number}{} does not match expected {}{}",
            ".".repeat(dots.min(8)),
            board.fullmove_number(),
            ".".repeat(expected_dots)
        )));
    }
    Ok((true, &rest[dots..]))
}
fn symbolic(s: &str) -> (&str, Option<u16>) {
    let bare = s.trim_end_matches(['!', '?']);
    let n = chessdb::annotation::move_quality_nag(&s[bare.len()..]);
    (bare, n)
}
fn parse_line<R: BufRead>(
    lex: &mut Lexer<R>,
    mut board: Board,
    depth: usize,
) -> Result<(Line, Option<Fact<Score>>)> {
    if depth > MAX_DEPTH {
        return Err(invalid("PGN variation depth exceeds limit"));
    }
    let mut line = Line::default();
    let mut previous = None;
    let mut pending = Vec::new();
    let mut before = false;
    loop {
        match lex.next()? {
            Some(Token::Comment(s)) => {
                if before {
                    pending.push(s);
                } else if let Some(n) = line.moves.last_mut() {
                    n.annotation.after.push(s);
                } else {
                    line.initial_comments.push(s);
                }
            }
            Some(Token::Nag(n)) => {
                if before {
                    return Err(invalid("NAG before move"));
                }
                line.moves
                    .last_mut()
                    .ok_or_else(|| invalid("NAG without move"))?
                    .annotation
                    .nags
                    .push(n);
            }
            Some(Token::Open) => {
                if before {
                    return Err(invalid("variation before move"));
                }
                let start = previous.ok_or_else(|| invalid("variation without preceding move"))?;
                let (alt, _) = parse_line(lex, start, depth + 1)?;
                if alt.moves.is_empty() {
                    return Err(invalid("empty variation"));
                }
                line.moves.last_mut().unwrap().alternatives.push(alt);
            }
            Some(Token::Close) => {
                if depth == 0 {
                    return Err(invalid("unexpected closing variation"));
                }
                if before || !pending.is_empty() {
                    return Err(invalid("unfinished move in variation"));
                }
                return Ok((line, None));
            }
            Some(Token::Word(s)) => {
                let (numbered, s) = numbered(&s, &board)?;
                if numbered {
                    if before {
                        return Err(invalid("duplicate PGN move indicator before move"));
                    }
                    before = true;
                }
                if s.is_empty() {
                    continue;
                }
                if let Some(r) = result(s) {
                    if before || !pending.is_empty() {
                        return Err(invalid("unfinished move before result"));
                    }
                    if depth != 0 {
                        return Err(invalid("result inside variation"));
                    }
                    return Ok((line, Some(r)));
                }
                let (san, nag) = symbolic(s);
                if san.is_empty() || (nag.is_none() && san.len() != s.len()) {
                    return Err(invalid("invalid symbolic NAG"));
                }
                let mv = san_to_move(&board, san)
                    .ok_or_else(|| Error::Invalid(format!("invalid SAN {san}")))?;
                if mv != Move::NULL && !board.legal_moves().contains(&mv) {
                    return Err(invalid("noncanonical PGN move"));
                }
                previous = Some(board);
                board.play(mv).map_err(|_| invalid("illegal PGN move"))?;
                line.moves.push(Node {
                    word: mv.word(),
                    annotation: Annotation {
                        before: std::mem::take(&mut pending),
                        after: vec![],
                        nags: nag.into_iter().collect(),
                    },
                    alternatives: vec![],
                });
                before = false;
            }
            Some(Token::Tag(..)) => return Err(invalid("PGN result missing before next record")),
            None => return Err(invalid("PGN result or variation close missing")),
        }
    }
}
fn date(value: Option<String>) -> Result<PartialDate> {
    let Some(s) = value else {
        return Ok(PartialDate::default());
    };
    let parts = s.split('.').collect::<Vec<_>>();
    if parts.len() != 3 {
        return Err(invalid("invalid PGN date"));
    }
    fn parse(s: &str, max: u16) -> Result<Option<u16>> {
        if !s.is_empty() && s.bytes().all(|b| b == b'?') {
            return Ok(None);
        }
        let n = s
            .parse::<u16>()
            .map_err(|_| invalid("invalid PGN date component"))?;
        if n == 0 {
            return Ok(None);
        }
        if n > max {
            return Err(invalid("PGN date component out of range"));
        }
        Ok(Some(n))
    }
    Ok(PartialDate {
        year: parse(parts[0], 9999)?.unwrap_or(0),
        month: parse(parts[1], 12)?.map(|x| x as u8),
        day: parse(parts[2], 31)?.map(|x| x as u8),
    })
}
fn rating(value: Option<String>) -> Result<Fact<u32>> {
    match value.as_deref() {
        None | Some("" | "?" | "-") => Ok(Fact::Missing),
        Some(s) => s
            .parse::<u32>()
            .map(|n| {
                if n == 0 {
                    Fact::Missing
                } else {
                    Fact::Value(n)
                }
            })
            .map_err(|_| invalid("invalid PGN rating")),
    }
}
fn rating_text(rating: Fact<u32>) -> Result<Option<String>> {
    match rating {
        Fact::Value(n) if n != 0 => Ok(Some(n.to_string())),
        Fact::Missing => Ok(None),
        _ => Err(Error::Unsupported(
            "rating not faithfully representable in PGN",
        )),
    }
}
fn known(value: Option<String>) -> Option<String> {
    value.filter(|s| !s.is_empty() && s != "?")
}
fn entity(value: Option<String>) -> Entity {
    Entity {
        id: None,
        name: known(value),
    }
}
/// Stream complete PGN games; earlier callbacks may have run on a later error.
/// UTF-8; explicit result required; IDs are one-based record ordinals.
/// Unknown variant names, malformed tags and nonstandard annotation syntax fail explicitly.
pub fn read_pgn(
    input: impl BufRead,
    cancel: &Cancel,
    mut visit: impl FnMut(Game) -> Result<()>,
) -> Result<u64> {
    let mut lex = Lexer {
        input,
        bytes: 0,
        cancel: cancel.clone(),
        pending: None,
    };
    let mut count = 0u64;
    loop {
        lex.bytes = 0;
        let mut tags = BTreeMap::new();
        loop {
            match lex.next()? {
                Some(Token::Tag(k, v)) => {
                    if tags.insert(k, v).is_some() {
                        return Err(invalid("duplicate PGN tag"));
                    }
                }
                Some(t) => {
                    lex.pending = Some(t);
                    break;
                }
                None if tags.is_empty() => return Ok(count),
                None => return Err(invalid("PGN movetext missing")),
            }
        }
        let variant = tags.remove("Variant");
        let c960 = match variant.as_deref() {
            None | Some("Standard") => false,
            Some("Chess960" | "Fischerandom" | "Fischer Random") => true,
            _ => return Err(Error::Unsupported("PGN variant")),
        };
        let setup = tags.remove("SetUp");
        let fen = tags.remove("FEN");
        if setup.as_deref().is_some_and(|v| v != "0" && v != "1")
            || setup.as_deref() == Some("1") && fen.is_none()
            || setup.as_deref() == Some("0") && fen.is_some()
        {
            return Err(invalid("inconsistent PGN setup"));
        }
        let start = match fen {
            Some(fen) => {
                let b =
                    gigachess::fen::parse_fen(&fen).map_err(|e| Error::Invalid(e.to_string()))?;
                let chess960 = if variant.is_some() {
                    c960
                } else {
                    b.is_chess960()
                };
                let board = fen_with_variant(&fen, chess960)?;
                Start::Fen {
                    fen: board.to_fen(),
                    chess960,
                }
            }
            None if c960 => return Err(invalid("Chess960 requires setup FEN")),
            None => Start::Standard,
        };
        let (line, actual) = parse_line(&mut lex, start.board()?, 0)?;
        let actual = actual.ok_or_else(|| invalid("missing result"))?;
        if let Some(tag) = tags.remove("Result") {
            if result(&tag) != Some(actual) {
                return Err(invalid("PGN result mismatch"));
            }
        }
        count = count
            .checked_add(1)
            .ok_or_else(|| invalid("PGN game count overflow"))?;
        let header = Header {
            id: GameId(count),
            white: entity(tags.remove("White")),
            black: entity(tags.remove("Black")),
            event: entity(tags.remove("Event")),
            site: entity(tags.remove("Site")),
            date: date(tags.remove("Date"))?,
            white_elo: rating(tags.remove("WhiteElo"))?,
            black_elo: rating(tags.remove("BlackElo"))?,
            result: actual,
            eco: known(tags.remove("ECO")),
            round: known(tags.remove("Round")),
            tags,
            mainline_plies: u32::try_from(line.moves.len())
                .map_err(|_| invalid("ply count overflow"))?,
        };
        cancel.check()?;
        visit(Game {
            header,
            start,
            line,
        })?;
    }
}

/// Write a normalized PGN representation of one game. IDs and entity IDs have
/// no standard PGN equivalent: game ordinal is external; entity IDs and
/// unknown result are rejected instead of silently claiming a lossless export.
pub fn write_pgn(game: &Game, mut out: impl std::io::Write, cancel: &Cancel) -> Result<()> {
    use gigachess::san::move_to_san;
    fn io(e: std::io::Error) -> Error {
        Error::Io(e.to_string())
    }
    fn result_text(r: Fact<Score>) -> Result<&'static str> {
        match r {
            Fact::Value(Score::WhiteWin) => Ok("1-0"),
            Fact::Value(Score::BlackWin) => Ok("0-1"),
            Fact::Value(Score::Draw) => Ok("1/2-1/2"),
            Fact::Missing => Ok("*"),
            _ => Err(Error::Unsupported(
                "result not faithfully representable in PGN",
            )),
        }
    }
    fn tag(out: &mut impl std::io::Write, key: &str, value: &str) -> Result<()> {
        if key.is_empty()
            || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || value.contains(['\n', '\r'])
        {
            return Err(invalid("invalid PGN tag"));
        }
        writeln!(
            out,
            "[{key} \"{}\"]",
            value.replace('\\', "\\\\").replace('"', "\\\"")
        )
        .map_err(io)
    }
    fn comments(out: &mut impl std::io::Write, values: &[String]) -> Result<()> {
        for value in values {
            if value.contains('}') {
                return Err(Error::Unsupported("PGN comment contains closing brace"));
            }
            write!(out, "{{{value}}} ").map_err(io)?;
        }
        Ok(())
    }
    fn line(
        out: &mut impl std::io::Write,
        mut b: Board,
        l: &Line,
        c: &Cancel,
        depth: usize,
    ) -> Result<()> {
        if depth > MAX_DEPTH {
            return Err(invalid("PGN variation depth exceeds limit"));
        }
        comments(out, &l.initial_comments)?;
        for n in &l.moves {
            c.check()?;
            let dots = if b.turn() == gigachess::Color::White {
                "."
            } else {
                "..."
            };
            write!(out, "{}{dots} ", b.fullmove_number()).map_err(io)?;
            comments(out, &n.annotation.before)?;
            let mv = Move::from_word(n.word);
            if mv != Move::NULL && !b.legal_moves().contains(&mv) {
                return Err(invalid("invalid move in PGN export"));
            }
            let san = move_to_san(&b, mv).ok_or_else(|| invalid("invalid SAN in PGN export"))?;
            write!(out, "{san} ").map_err(io)?;
            for nag in &n.annotation.nags {
                write!(out, "${nag} ").map_err(io)?;
            }
            comments(out, &n.annotation.after)?;
            for alt in &n.alternatives {
                if alt.moves.is_empty() {
                    return Err(invalid("empty variation"));
                }
                write!(out, "(").map_err(io)?;
                line(out, b, alt, c, depth + 1)?;
                write!(out, ") ").map_err(io)?;
            }
            b.play(mv).map_err(|_| invalid("illegal export move"))?;
        }
        Ok(())
    }
    cancel.check()?;
    let h = &game.header;
    if h.mainline_plies as usize != game.line.moves.len() {
        return Err(invalid("header ply count mismatch"));
    }
    let r = result_text(h.result)?;
    let mut tags = h.tags.clone();
    for (key, entity) in [
        ("White", &h.white),
        ("Black", &h.black),
        ("Event", &h.event),
        ("Site", &h.site),
    ] {
        if entity.id.is_some() {
            return Err(Error::Unsupported("entity ID in PGN"));
        }
        if let Some(name) = &entity.name {
            if tags.insert(key.into(), name.clone()).is_some() {
                return Err(invalid("reserved PGN tag collision"));
            }
        } else if tags.contains_key(key) {
            return Err(invalid("reserved PGN tag collision"));
        }
    }
    for key in [
        "Date", "Round", "Result", "ECO", "WhiteElo", "BlackElo", "SetUp", "FEN", "Variant",
    ] {
        if tags.contains_key(key) {
            return Err(invalid("reserved PGN tag collision"));
        }
    }
    let b = game.start.board()?;
    let d = &h.date;
    if d.year_opt().is_some() || d.month.is_some() || d.day.is_some() {
        tags.insert(
            "Date".into(),
            format!(
                "{}.{}.{}",
                d.year_opt().map_or("????".into(), |x| format!("{x:04}")),
                d.month.map_or("??".into(), |x| format!("{x:02}")),
                d.day.map_or("??".into(), |x| format!("{x:02}"))
            ),
        );
    }
    for (k, v) in [
        ("Round", h.round.clone()),
        ("ECO", h.eco.clone()),
        ("WhiteElo", rating_text(h.white_elo)?),
        ("BlackElo", rating_text(h.black_elo)?),
    ] {
        if let Some(v) = v {
            tags.insert(k.into(), v);
        }
    }
    tags.insert("Result".into(), r.into());
    if game.start != Start::Standard {
        tags.insert("SetUp".into(), "1".into());
        tags.insert("FEN".into(), b.to_fen());
        if b.is_chess960() {
            tags.insert("Variant".into(), "Chess960".into());
        }
    }
    for (k, v) in tags {
        tag(&mut out, &k, &v)?;
    }
    writeln!(out).map_err(io)?;
    line(&mut out, b, &game.line, cancel, 0)?;
    writeln!(out, "{r}\n").map_err(io)
}

#[cfg(test)]
mod shared_symbol_adoption {
    use super::symbolic;
    #[test]
    fn exact_pgn_suffixes_and_invalid_tokens() {
        for (suffix, n) in [
            ("!", 1),
            ("?", 2),
            ("!!", 3),
            ("??", 4),
            ("!?", 5),
            ("?!", 6),
        ] {
            let token = format!("e4{suffix}");
            assert_eq!(symbolic(&token), ("e4", Some(n)));
        }
        for token in ["e4!!!", "e4??!"] {
            assert_eq!(symbolic(token), ("e4", None));
        }
        for token in ["e4", "e4$1", "e4！"] {
            assert_eq!(symbolic(token), (token, None));
        }
    }
}
