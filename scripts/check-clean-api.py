#!/usr/bin/env python3
"""Verify the default public API of plybyte, plybyte-native, and plybyte-lmdb-sys
with a positive external consumer test and compile-fail checks for legacy symbols."""
import argparse
import json
import os
import pathlib
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
ORDER_NAMES = ["plybyte-core", "plybyte-lmdb-sys", "plybyte-heed3", "plybyte-index", "plybyte-native", "plybyte"]

POSITIVE_TEST = r'''
use plybyte::{
    query::{self as q, QueryPages},
    Cancel, GameId, NativeDatabase, NativeOptions, ProfileOptions, StorageProfile,
    DATABASE_EXTENSION, FORMAT_REVISION, INDEX_VERSION,
};
use std::io::Cursor;

#[test]
fn default_public_api_contract() {
    assert_eq!(DATABASE_EXTENSION, "pbyte");
    assert_eq!(FORMAT_REVISION, 1);
    assert_eq!(INDEX_VERSION, 1);
    assert_eq!(ProfileOptions::default(), ProfileOptions::BALANCED);
    assert_eq!(StorageProfile::default(), StorageProfile::Balanced);
    assert_eq!(NativeDatabase::runtime_version(), (1, 0, 3));

    let dir = std::env::temp_dir().join(format!("plybyte-clean-api-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db_path = dir.join("masters.pbyte");
    let archive = dir.join("archive.pbyte");
    let bad_pb = dir.join("legacy.pb");
    let opts = NativeOptions::default();
    let c = Cancel::default();

    assert!(NativeDatabase::create(&bad_pb, ProfileOptions::BALANCED, opts).is_err());
    let db = NativeDatabase::create(&db_path, ProfileOptions::BALANCED, opts).unwrap();
    let pgn = "[Event \"Clean\"]\n[White \"Alpha\"]\n[Black \"Beta\"]\n[Result \"*\"]\n\n1. e4 e5 *\n";
    let rep = db.import_pgn(Cursor::new(pgn.as_bytes()), 8, &c).unwrap();
    assert_eq!(rep.committed, 1);
    assert_eq!(db.profile().unwrap(), ProfileOptions::BALANCED);
    let sid = db.set_profile(rep.snapshot, ProfileOptions::EXTENDED, &c).unwrap();
    assert_eq!(db.profile().unwrap(), ProfileOptions::EXTENDED);
    let sid = db.rebuild_profile(sid, &c).unwrap();
    db.prepare_profile_copy(sid, &archive, ProfileOptions::COMPACT, opts, &c).unwrap();
    db.close();

    let ro = NativeDatabase::open_read_only(&archive, opts).unwrap();
    assert_eq!(ro.profile().unwrap(), ProfileOptions::COMPACT);
    let caps = ro.capabilities(&c).unwrap();
    assert_eq!(caps.format_revision, 1);
    assert_eq!(caps.index_version, 1);
    ro.read(&c, |s| {
        let p = s.page(&q::Query::new(q::Expr::True), &q::PageRequest::new(10).unwrap().with_total(), q::Cancellation::default())?;
        assert_eq!(p.exact_total, Some(1));
        assert_eq!(p.ids, vec![GameId(1)]);
        Ok(())
    }).unwrap();
    ro.close();
    let _ = std::fs::remove_dir_all(&dir);
}
'''

COMPILE_FAIL_CASES = [
    ("native_unified_api_private", "use plybyte_native::unified_api;"),
    ("native_runtime_guard_private", "use plybyte_native::runtime_guard;"),
    ("native_sequence_support_private", "use plybyte_native::sequence_support;"),
    ("native_database_private", "use plybyte_native::database;"),
    ("native_encode_private", "fn f() { let _ = plybyte_native::encode; }"),
    ("native_decode_private", "fn f() { let _ = plybyte_native::decode; }"),
    ("native_decode_header_private", "fn f() { let _ = plybyte_native::decode_header; }"),
    ("native_index_options_hidden", "use plybyte_native::IndexOptions;"),
    ("native_summary_mode_hidden", "use plybyte_native::SummaryMode;"),
    ("native_unified_lab_hidden", "use plybyte_native::UnifiedLab;"),
    ("native_fragment_diag_hidden", "use plybyte_native::FragmentDiagnostics;"),
    ("native_advanced_hidden", "use plybyte_native::advanced;"),
    ("native_research_hidden", "use plybyte_native::research;"),
    ("native_caps_no_indexes", "fn f(c: plybyte_native::NativeCapabilities) { let _ = c.indexes; }"),
    ("facade_cbvault_bridge_removed", "use plybyte::cbvault_bridge;"),
    ("facade_native_import_removed", "use plybyte::native_import;"),
    ("facade_research_hidden", "use plybyte::research;"),
    ("facade_index_options_hidden", "use plybyte::IndexOptions;"),
    ("facade_unified_lab_hidden", "use plybyte::UnifiedLab;"),
    ("facade_summary_mode_hidden", "use plybyte::SummaryMode;"),
    ("facade_create_research_indexed", "fn f() { let _ = plybyte::NativeDatabase::create_research_indexed; }"),
    ("facade_set_indexes", "fn f(db: &plybyte::NativeDatabase) { let _ = db.set_indexes; }"),
    ("facade_rebuild_indexes", "fn f(db: &plybyte::NativeDatabase) { let _ = db.rebuild_indexes; }"),
    ("facade_prepare_indexed_copy", "fn f(db: &plybyte::NativeDatabase) { let _ = db.prepare_indexed_copy; }"),
    ("facade_storage_adaptive_removed", "fn f() { let _ = plybyte::StorageProfile::Adaptive; }"),
    ("facade_storage_ext_adaptive_removed", "fn f() { let _ = plybyte::StorageProfile::ExtendedAdaptive; }"),
    ("facade_profile_adaptive_removed", "fn f() { let _ = plybyte::ProfileOptions::ADAPTIVE; }"),
    ("facade_profile_ext_adaptive_removed", "fn f() { let _ = plybyte::ProfileOptions::EXTENDED_ADAPTIVE; }"),
    ("sys_unprefixed_mdb_version_removed", "fn f() { let _ = plybyte_lmdb_sys::mdb_version; }"),
]


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--config", type=pathlib.Path, help="Cargo config for local-registry unpacked archive check")
    ap.add_argument("--workspace", type=pathlib.Path, help="Workspace root for direct check")
    ap.add_argument("--version", default="0.4.0")
    ap.add_argument("--msrv", default=None)
    args = ap.parse_args()

    if bool(args.config) == bool(args.workspace):
        ap.error("pass exactly one of --config or --workspace")

    env = dict(os.environ)
    if args.msrv:
        env["RUSTUP_TOOLCHAIN"] = args.msrv
    env.setdefault("CARGO_INCREMENTAL", "0")
    env.setdefault("CARGO_BUILD_JOBS", "2")

    with tempfile.TemporaryDirectory(prefix="plybyte-clean-api-") as tmp:
        proj = pathlib.Path(tmp)
        (proj / "src").mkdir()
        (proj / "tests").mkdir()
        (proj / "src/lib.rs").write_text("")
        (proj / "tests/default_consumer.rs").write_text(POSITIVE_TEST)

        if args.config:
            deps = f'plybyte = "={args.version}"\nplybyte-native = "={args.version}"\nplybyte-lmdb-sys = "={args.version}"\n'
            base_cmd = ["cargo", "--config", str(args.config.resolve())]
        else:
            ws = args.workspace.resolve()
            deps = (
                f'plybyte = {{ path = {json.dumps((ws / "crates/plybyte").as_posix())} }}\n'
                f'plybyte-native = {{ path = {json.dumps((ws / "crates/plybyte-native").as_posix())} }}\n'
                f'plybyte-lmdb-sys = {{ path = {json.dumps((ws / "vendor/lmdb-master3-sys").as_posix())} }}\n'
            )
            base_cmd = ["cargo"]

        (proj / "Cargo.toml").write_text(
            f'[package]\nname = "clean-api-probe"\nversion = "0.0.0"\nedition = "2021"\n[workspace]\n[dependencies]\n{deps}'
        )

        # Positive default-feature external consumer test
        subprocess.run([*base_cmd, "test", "--test", "default_consumer"], cwd=proj, env=env, check=True)
        print("POSITIVE DEFAULT-FEATURE CONSUMER TEST PASSED")

        # Compile-fail checks (compile each as a lib example without re-linking deps)
        for name, snippet in COMPILE_FAIL_CASES:
            (proj / "src/lib.rs").write_text(snippet + "\n")
            res = subprocess.run(
                [*base_cmd, "check", "--lib"],
                cwd=proj,
                env=env,
                text=True,
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
            )
            if res.returncode == 0:
                raise SystemExit(f"FAIL: compile-fail case unexpectedly compiled: {name}\n{snippet}")
            err_codes = [tok for tok in ("E0412", "E0425", "E0432", "E0433", "E0599", "E0603", "E0609", "E0616") if tok in res.stdout]
            if not err_codes:
                raise SystemExit(f"FAIL: compile-fail case {name} failed without expected visibility/resolution error:\n{res.stdout}")
            print(f"  REJECTED OK: {name} ({','.join(err_codes)})")

    print(f"CLEAN_API_AUDIT_PASSED: 1 positive + {len(COMPILE_FAIL_CASES)} compile-fail checks")


if __name__ == "__main__":
    main()
