use std::{fs, path::Path, process::Command};

fn json(args: &[&str]) -> serde_json::Value {
    let out = Command::new(env!("CARGO_BIN_EXE_plybyte"))
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{:?}: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
fn run(args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_plybyte"))
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{:?}: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}
fn version() {
    let out = Command::new(env!("CARGO_BIN_EXE_plybyte"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap().trim(),
        "plybyte 0.4.0"
    );
}
#[test]
fn actual_cli_pgn_and_jsonl_roundtrip() {
    version();
    let d = std::env::temp_dir().join(format!("plybyte-cli-contract-{}", std::process::id()));
    fs::create_dir(&d).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _guard = Cleanup(d.clone());
    let pgn = d.join("input.pgn");
    let db = d.join("test.pbyte");
    let db2 = d.join("second.pbyte");
    let out = d.join("first.jsonl");
    let out2 = d.join("second.jsonl");
    let pgnout = d.join("first.pgn");
    let pgnout2 = d.join("second.pgn");
    fs::write(&pgn,b"[Event \"Synthetic\"]\n[White \"Alpha\"]\n[Black \"Beta\"]\n[Result \"*\"]\n\n1. e4 {main} (1. d4 d5 {variant}) e5 2. Nf3 $1 *\n\n[White \"Gamma\"]\n[Black \"Beta\"]\n[Result \"*\"]\n\n1. d4 d5 2. c4 *\n").unwrap();
    let s = |p: &Path| p.to_str().unwrap().to_owned();
    let (p, d1, d2, o1, o2, p1, p2) = (
        s(&pgn),
        s(&db),
        s(&db2),
        s(&out),
        s(&out2),
        s(&pgnout),
        s(&pgnout2),
    );
    json(&["create", &d1, "balanced"]);
    assert_eq!(json(&["import", &d1, &p])["committed"], 2);
    assert_eq!(json(&["verify", &d1])["verified"], 2);
    let search = json(&[
        "search", &d1, "--player", "Alpha", "--limit", "25", "--count",
    ]);
    assert_eq!(search["exact_total"], 1);
    run(&["get", &d1, "1"]);
    run(&["export", &d1, &o1]);
    run(&["export", &d1, &p1]);
    json(&["create", &d2, "compact"]);
    assert_eq!(json(&["import", &d2, &o1])["committed"], 2);
    assert_eq!(json(&["verify", &d2])["verified"], 2);
    run(&["export", &d2, &o2]);
    run(&["export", &d2, &p2]);
    assert_eq!(fs::read(p1).unwrap(), fs::read(p2).unwrap());
    let records = |p: &str| {
        fs::read_to_string(p)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(records(&o1), records(&o2));
}
