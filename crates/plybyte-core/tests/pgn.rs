use plybyte_core::{
    pgn::{read_pgn, write_pgn},
    *,
};
fn parse(s: &str) -> Result<Vec<Game>> {
    let mut games = vec![];
    read_pgn(s.as_bytes(), &Cancel::default(), |g| {
        games.push(g);
        Ok(())
    })?;
    Ok(games)
}
#[test]
fn annotated_nested_roundtrip() {
    let input="[Event \"Test\"]\n[White \"Åsa\"]\n[Date \"2026.??.??\"]\n[Result \"*\"]\n[Custom \"a \\\"quote\\\"\"]\n\n{initial} 1. {before} e4!? $14 {[%eval 0.25] עברית} (1. d4 $5 d5 (1... Nf6)) e5 2. Nf3 *\n";
    let games = parse(input).unwrap();
    let g = &games[0];
    assert_eq!(g.line.initial_comments, ["initial"]);
    let n = &g.line.moves[0];
    assert_eq!(n.annotation.before, ["before"]);
    assert_eq!(n.annotation.nags, [5, 14]);
    assert_eq!(n.alternatives[0].moves[1].alternatives.len(), 1);
    assert_eq!(g.header.tags["Custom"], "a \"quote\"");
    let mut bytes = vec![];
    write_pgn(g, &mut bytes, &Cancel::default()).unwrap();
    assert_eq!(games, parse(std::str::from_utf8(&bytes).unwrap()).unwrap());
}
#[test]
fn setup_promotion_and_chess960() {
    let g = parse("[SetUp \"1\"]\n[FEN \"4k3/P7/8/8/8/8/8/4K3 w - - 0 1\"]\n\n1. a8=N *").unwrap();
    assert_eq!(g[0].line.moves[0].word >> 12, 1);
    let g=parse("[SetUp \"1\"]\n[FEN \"4k3/8/8/8/8/8/8/RK5R w AH - 0 1\"]\n[Variant \"Chess960\"]\n\n1. O-O *").unwrap();
    assert!(g[0].start.board().unwrap().is_chess960());
    let mut out = vec![];
    write_pgn(&g[0], &mut out, &Cancel::default()).unwrap();
    assert_eq!(g, parse(std::str::from_utf8(&out).unwrap()).unwrap());
}
#[test]
fn malformed_input_and_cancel() {
    for bad in [
        "1. e5 *",
        "1. e4 (1. d4 *",
        "1. e4 {broken",
        "1. e4",
        "[Result \"1-0\"]\n1. e4 *",
        "[Event \"a\"][Event \"b\"] *",
        "1. e4 $999999 *",
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
    let c = Cancel::default();
    c.cancel();
    assert_eq!(
        read_pgn("*".as_bytes(), &c, |_| Ok(())),
        Err(Error::Cancelled)
    );
}
#[test]
fn multiple_records_and_unknown_values() {
    let g=parse("[White \"?\"]\n[Date \"????.??.??\"]\n[WhiteElo \"?\"]\n\n1.e4 *\n\n[Result \"1/2-1/2\"]\n1.d4 1/2-1/2").unwrap();
    assert_eq!(g.len(), 2);
    assert_eq!(g[1].header.id, GameId(2));
    assert_eq!(g[0].header.white.name, None);
    assert_eq!(g[0].header.date, PartialDate::default());
}

#[test]
fn explicit_move_indicators_are_branch_local_and_validated() {
    for valid in [
        "1.e4 1...e5 2. Nf3 *",
        "1. e4 -- 2. Nf3 *",
        "1. e4 (1. d4 1... Nf6 (1... d5)) 1... e5 *",
        "[SetUp \"1\"]\n[FEN \"4k3/8/8/8/8/8/4P3/4K3 b - - 0 42\"]\n42... Kf7 43. e4 *",
    ] {
        assert!(parse(valid).is_ok(), "{valid}");
    }
    for invalid in [
        "99... e4 *",
        "1... e4 *",
        "1.. e4 *",
        "1.... e4 *",
        "2. e4 *",
        "1. 1. e4 *",
        "1. e4 2... e5 *",
        "1. e4 (2. d4) e5 *",
        "1. e4 -- 3. Nf3 *",
        "999999999999999999999999. e4 *",
    ] {
        assert!(parse(invalid).is_err(), "{invalid}");
    }
}

#[test]
fn canonical_rating_facts_preserve_width_and_reject_lossy_export() {
    let games = parse("[WhiteElo \"65536\"]\n[BlackElo \"4294967295\"]\n\n1. e4 *").unwrap();
    assert_eq!(games[0].header.white_elo, Fact::Value(65_536));
    assert_eq!(games[0].header.black_elo, Fact::Value(u32::MAX));
    let mut out = Vec::new();
    write_pgn(&games[0], &mut out, &Cancel::default()).unwrap();
    assert_eq!(games, parse(std::str::from_utf8(&out).unwrap()).unwrap());
    for marker in ["", "?", "-", "0", "00"] {
        let input = format!("[WhiteElo \"{marker}\"]\n\n1. e4 *");
        assert_eq!(parse(&input).unwrap()[0].header.white_elo, Fact::Missing);
    }
    assert!(parse("[WhiteElo \"4294967296\"]\n\n1. e4 *").is_err());
    for fact in [Fact::Undecodable, Fact::Unsupported, Fact::Value(0)] {
        let mut game = games[0].clone();
        game.header.white_elo = fact;
        assert!(write_pgn(&game, &mut Vec::new(), &Cancel::default()).is_err());
    }
}

#[test]
fn pgnvault_bounded_adapter_preserves_ordinals_and_callback_error() {
    let cancel = Cancel::default();
    let mut ids = Vec::new();
    let r = read_pgn("1. e4 * 1. d4 * 1. c4 *".as_bytes(), &cancel, |game| {
        ids.push(game.header.id);
        if ids.len() == 2 {
            return Err(Error::Invalid("caller abort".into()));
        }
        Ok(())
    });
    assert_eq!(r, Err(Error::Invalid("caller abort".into())));
    assert_eq!(ids, [GameId(1), GameId(2)]);
}

#[test]
fn pgnvault_bounded_adapter_rejects_oversize_record_before_callback() {
    let mut oversized = String::from("1. e4 ");
    let body = "a".repeat(512 * 1024);
    for _ in 0..65 {
        oversized.push('{');
        oversized.push_str(&body);
        oversized.push_str("} ");
    }
    oversized.push('*');
    assert!(oversized.len() > 32 * 1024 * 1024);
    let mut calls = 0;
    let result = read_pgn(oversized.as_bytes(), &Cancel::default(), |_| {
        calls += 1;
        Ok(())
    });
    assert_eq!(result, Err(Error::ResourceLimit));
    assert_eq!(calls, 0);
}

#[test]
fn missing_result_is_not_silently_replaced_by_unfinished() {
    let mut games = parse("1. e4 *").unwrap();
    let g = &mut games[0];
    assert_eq!(g.header.result, Fact::Missing);
    g.header.result = Fact::Value(Score::Unfinished);
    let mut bytes = Vec::new();
    assert!(write_pgn(g, &mut bytes, &Cancel::default()).is_err());
    assert!(bytes.is_empty());
}

#[test]
fn pgn_collection_uses_blank_line_record_framing() {
    let games = parse("[Event \"One\"]\n\n1. e4 e5 *\n\n[Event \"Two\"]\n\n1. d4 d5 *").unwrap();
    let mut out = Vec::new();
    for g in &games {
        write_pgn(g, &mut out, &Cancel::default()).unwrap();
    }
    let text = std::str::from_utf8(&out).unwrap();
    assert!(text.contains("*\n\n[Event \"Two\"]"), "{text}");
    assert!(text.ends_with("*\n\n"));
    assert_eq!(games, parse(text).unwrap());
}
