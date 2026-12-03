use std::{ffi::OsString, process::ExitCode};
fn help() {
    println!("PlyByte — chess database engine foundation\n\nUsage: plybyte [--help|--version|contract|native-summary PATH]\n\n  contract       Print semantic contract version and storage status\n  native-summary Count native mainline games/plies (requires cbvault feature)");
}
fn run(mut args: impl Iterator<Item = OsString>) -> Result<(), String> {
    let command = args.next();
    match command.as_deref().and_then(|s| s.to_str()) {
        None | Some("--help" | "-h") => help(),
        Some("--version" | "-V") => println!("plybyte {}", env!("CARGO_PKG_VERSION")),
        Some("contract") => println!(
            "Semantic contract v{}; production storage not selected",
            plybyte::CONTRACT_VERSION
        ),
        Some("native-summary") => {
            let path = args.next().ok_or("native-summary requires a path")?;
            native_summary(&path)?;
        }
        Some(other) => return Err(format!("unknown command: {other}")),
    }
    if args.next().is_some() {
        return Err("unexpected extra argument".into());
    }
    Ok(())
}
#[cfg(feature = "cbvault")]
fn native_summary(path: &std::ffi::OsStr) -> Result<(), String> {
    let report = plybyte::cbvault_bridge::stream_mainlines(
        std::path::Path::new(path),
        false,
        &plybyte::Cancel::default(),
        |_| Ok(()),
    )
    .map_err(|e| e.to_string())?;
    println!(
        "games={} plies={} skipped_non_games={}",
        report.games, report.plies, report.skipped_non_games
    );
    Ok(())
}
#[cfg(not(feature = "cbvault"))]
fn native_summary(_: &std::ffi::OsStr) -> Result<(), String> {
    Err("native-summary requires the cbvault feature".into())
}
fn main() -> ExitCode {
    match run(std::env::args_os().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("plybyte: {e}");
            ExitCode::FAILURE
        }
    }
}
