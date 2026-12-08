//! Small original semantic fixture, distinct from performance corpora.
use crate::sample_game;
use plybyte_core::*;

/// Fixture diversity: unknowns, ties, repeated positions, recursive variations,
/// Unicode, promotions, castling and en-passant setups.
/// All moves are interpreted by GigaChess via the shared PGN reader.
pub fn semantic_games() -> Result<Vec<Game>> {
    let pgn = r#"[White "Åsa"]
[Black "Иван"]
[Date "2024.02.??"]
[WhiteElo "2550"]
[BlackElo "2600"]
[ECO "B90"]
[Result "0-1"]

{Start} 1. e4 $1 {[%clk 0:02:03] שלום} (1. d4 d5 (1... Nf6 $5)) c5 2. Nf3 d6 0-1

[White "ÅSA"]
[Black "李"]
[Date "2017.??.??"]
[WhiteElo "2500"]
[BlackElo "2500"]
[ECO "B20"]
[Result "0-1"]

1. e4 c5 0-1

[White "Unknown"]
[Date "????.??.??"]
[Result "*"]

*

[SetUp "1"]
[FEN "4k3/P7/8/8/8/8/8/4K3 w - - 0 1"]
[Result "*"]

1. a8=N (1. a8=B) (1. a8=R+) (1. a8=Q+) *

[SetUp "1"]
[FEN "4k3/8/8/8/8/8/p7/4K3 b - - 0 1"]
[Result "*"]

1... a1=N (1... a1=Q+) *

[SetUp "1"]
[FEN "4k3/8/8/8/8/8/8/RK5R w AH - 0 1"]
[Variant "Chess960"]
[Result "*"]

1. O-O (1. O-O-O) *

[SetUp "1"]
[FEN "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1"]
[Result "*"]

1. exd6 *

[SetUp "1"]
[FEN "k3r3/8/8/3pP3/8/8/8/4K3 w - d6 0 1"]
[Result "*"]

1. e6 *

[SetUp "1"]
[FEN "4k3/8/8/8/8/8/8/4K3 w - - 0 1"]
[Variant "Chess960"]
[Result "*"]

1. Kd1 *
"#;
    let mut games = vec![sample_game()];
    pgn::read_pgn(pgn.as_bytes(), &Cancel::default(), |mut g| {
        g.header.id = GameId(games.len() as u64 + 1);
        games.push(g);
        Ok(())
    })?;
    let mut unknown = sample_game();
    unknown.header.id = GameId(games.len() as u64 + 1);
    unknown.header.result = Fact::Missing;
    unknown.header.date = PartialDate::default();
    unknown.header.white.name = None;
    unknown.header.white_elo = Fact::Missing;
    unknown
        .header
        .tags
        .insert("Fixture".into(), "unknown result, logical record".into());
    games.push(unknown);
    Ok(games)
}
/// Setup and terminal positions cover exact equivalence and scope beyond the
/// performance corpus's ordinary mainline starts.
pub fn semantic_queries(games: &[Game]) -> Vec<Query> {
    let mut qs = crate::suite::standard_queries();
    for g in games {
        if g.start != Start::Standard {
            qs.push(Query {
                filter: Filter::All,
                position: Some(PositionQuery {
                    position: Position::Exact(g.start.clone()),
                    scope: Scope::AllVariations,
                    occurrences: Occurrences::All,
                }),
                sort: Sort::Id,
            });
        }
    }
    qs
}
