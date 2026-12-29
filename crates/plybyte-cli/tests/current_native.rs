#![cfg(feature = "cbvault")]
use plybyte::*;
use std::{fs, path::PathBuf, process::Command};

#[test]
#[ignore = "requires checksum-verified authorized real native corpus"]
fn current_cbvault_cli_direct_import() {
    let source = PathBuf::from(
        std::env::var_os("PLYBYTE_NATIVE_SOURCE").expect("explicit fixture required"),
    );
    let count: u64 = std::env::var("PLYBYTE_NATIVE_COUNT")
        .expect("explicit count required")
        .parse()
        .unwrap();
    let root = std::env::temp_dir().join(format!("plybyte-cli-native-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());
    let path = root.join("native.pbyte");
    let run = |args: &[&std::ffi::OsStr]| {
        let o = Command::new(env!("CARGO_BIN_EXE_plybyte"))
            .args(args)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "CLI failure: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        serde_json::from_slice::<serde_json::Value>(&o.stdout).unwrap()
    };
    let os = std::ffi::OsStr::new;
    run(&[os("create"), path.as_os_str(), os("compact")]);
    let imported = run(&[os("import"), path.as_os_str(), source.as_os_str()]);
    assert_eq!(imported["committed"], count);
    assert_eq!(run(&[os("verify"), path.as_os_str()])["verified"], count);
    let c = Cancel::default();
    let db = NativeDatabase::open_read_only(&path, Default::default()).unwrap();
    let mut ordinal = 0u64;
    let mut coverage = cbvault::logical::NativeCoverage::default();
    let catalogue = db
        .read(&c, |session| {
            cbvault::logical::stream_playable_records(
                &source,
                records::Eligibility::Games,
                &c,
                |mut item| {
                    ordinal += 1;
                    let actual = session.record(GameId(ordinal))?;
                    // Only destination-local record ID is newly assigned. All source
                    // typed attributes, comments, NAGs, move trees, and facts must match.
                    item.record.game.header.id = GameId(ordinal);
                    assert_eq!(
                        actual, item.record,
                        "full direct native typed parity, ordinal {ordinal}"
                    );
                    coverage.accumulate(&item.coverage);
                    Ok(())
                },
            )
        })
        .unwrap();
    assert_eq!(ordinal, count);
    assert_eq!(
        imported["coverage"],
        serde_json::to_value(coverage).unwrap()
    );
    assert_eq!(
        imported["catalogue"],
        serde_json::to_value(catalogue).unwrap()
    );
    db.close();
    println!("CURRENT_CBV_DIRECT_OK records={count}");
}
