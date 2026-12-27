use serde_json::{json, Value};
use std::{
    path::PathBuf,
    process::{Command, Output},
};
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_plybyte"))
        .args(args)
        .output()
        .unwrap()
}
fn success(args: &[&str]) -> Value {
    let out = run(args);
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
#[test]
fn canonical_cli_query_and_cursor() {
    let root =
        Scratch(std::env::temp_dir().join(format!("plybyte-cli-canonical-{}", std::process::id())));
    std::fs::create_dir(&root.0).unwrap();
    let db = root.0.join("masters.pbyte");
    let archive = root.0.join("archive.pbyte");
    let pgn = root.0.join("fixture.pgn");
    let cursor = root.0.join("cursor.json");
    std::fs::write(
        &pgn,
        r#"[Event "One"]
[White "Alpha"]
[Black "Beta"]
[Date "2024.01.01"]
[WhiteElo "2400"]
[BlackElo "2500"]
[ECO "B20"]
[Result "*"]

1. e4 e5 *

[Event "Two"]
[White "Gamma"]
[Black "Alpha"]
[Date "2025.01.01"]
[WhiteElo "2300"]
[BlackElo "2450"]
[Result "*"]

1. d4 d5 *
"#,
    )
    .unwrap();
    // Reject non-.pbyte extensions and obsolete profile names.
    assert!(!run(&["create", root.0.join("bad").to_str().unwrap()])
        .status
        .success());
    assert!(!run(&["create", root.0.join("bad.pb").to_str().unwrap()])
        .status
        .success());
    assert!(!run(&[
        "create",
        root.0.join("bad.pbyte").to_str().unwrap(),
        "adaptive"
    ])
    .status
    .success());
    assert!(!run(&[
        "create",
        root.0.join("bad.pbyte").to_str().unwrap(),
        "personal"
    ])
    .status
    .success());
    assert!(!run(&[
        "create",
        root.0.join("bad.pbyte").to_str().unwrap(),
        "reference"
    ])
    .status
    .success());

    let db = db.to_str().unwrap();
    success(&["create", db]);
    assert_eq!(success(&["profile", db])["profile"], json!("balanced"));
    success(&["import", db, pgn.to_str().unwrap()]);
    assert_eq!(
        success(&["profile", db, "extended"])["profile"],
        json!("extended")
    );
    success(&["rebuild-profile", db]);
    success(&[
        "prepare-profile-copy",
        db,
        archive.to_str().unwrap(),
        "compact",
    ]);
    assert_eq!(
        success(&["profile", archive.to_str().unwrap()])["profile"],
        json!("compact")
    );
    let first = success(&["search", db, "--player", "alpha", "--limit", "1", "--count"]);
    assert_eq!(first["ids"], json!([1]));
    assert_eq!(first["exact_total"], 2);
    assert!(first["next"].is_array());
    std::fs::write(&cursor, serde_json::to_vec(&first["next"]).unwrap()).unwrap();
    let next = success(&[
        "search",
        db,
        "--player",
        "alpha",
        "--limit",
        "1",
        "--cursor",
        cursor.to_str().unwrap(),
    ]);
    assert_eq!(next["ids"], json!([2]));
    assert!(next["next"].is_null());
    assert!(next["exact_total"].is_null());
    assert!(!run(&[
        "search",
        db,
        "--player",
        "beta",
        "--cursor",
        cursor.to_str().unwrap()
    ])
    .status
    .success());
    assert!(!run(&["search", db, "--limit", "0"]).status.success());
    assert!(!run(&["search", db, "--elo", "2500-2000"]).status.success());
    assert_eq!(
        success(&[
            "search",
            db,
            "--date",
            "2024",
            "--elo",
            "2400-2500",
            "--eco",
            "B20"
        ])["ids"],
        json!([1])
    );
    assert_eq!(success(&["fragment", db, "Pe4"])["ids"], json!([1]));
    let opening = success(&["opening", db]);
    assert_eq!(opening["total"], 2);
    assert_eq!(opening["continuations"].as_array().unwrap().len(), 2);
    success(&["delete", db, "2"]);
    assert!(!run(&[
        "search",
        db,
        "--player",
        "alpha",
        "--cursor",
        cursor.to_str().unwrap()
    ])
    .status
    .success());
}
