use plybyte::*;
use std::{
    io::{BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

fn help() {
    println!(
        "PlyByte {} native chess database CLI (pre-1.0 .pbyte format)\n\
    create DB.pbyte [compact|balanced|extended] [--material-bounds]\n\
    import DB.pbyte INPUT.pgn|INPUT.jsonl|INPUT.cbh|INPUT.2cbh\n\
    get DB.pbyte ID             complete annotated record (JSON)\n\
    search DB.pbyte [--player NAME] [--event NAME] [--date RANGE] [--elo RANGE] [--eco RANGE]\n\
    [--sort id|year|strongest] [--limit N] [--cursor FILE] [--count]\n\
    fragment DB.pbyte PATTERN [FIRST] [LAST] [LIMIT]\n\
    opening DB.pbyte [FEN]      exact first-mainline statistics\n\
    replace DB.pbyte RECORD.json  complete typed record\n\
    delete DB.pbyte ID\n\
    profile DB.pbyte [compact|balanced|extended] [--material-bounds]\n\
    opening-cache DB.pbyte [STARTS.json|clear]\n\
    rebuild-profile DB.pbyte\n\
    prepare-profile-copy DB.pbyte DESTINATION.pbyte [compact|balanced|extended] [--material-bounds]\n\
    reclaim-names DB.pbyte\n\
    verify DB.pbyte\n\
    compact DB.pbyte DESTINATION.pbyte\n\
    export DB.pbyte DESTINATION.pgn|DESTINATION.jsonl\n\
    stats DB.pbyte\n\
    contract | --version | native-summary PATH",
        env!("CARGO_PKG_VERSION")
    );
}
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn parse_profile(name: &str, material_bounds: bool) -> R<ProfileOptions> {
    let base = match name {
        "compact" => ProfileOptions::COMPACT,
        "balanced" => ProfileOptions::BALANCED,
        "extended" => ProfileOptions::EXTENDED,
        _ => {
            return Err("unknown storage profile (expected compact, balanced, or extended)".into())
        }
    };
    Ok(base.with_material_bounds(material_bounds))
}
fn profile_name(p: StorageProfile) -> &'static str {
    match p {
        StorageProfile::Compact => "compact",
        StorageProfile::Balanced => "balanced",
        StorageProfile::Extended => "extended",
    }
}
fn profile_json(p: ProfileOptions, occ: u64) -> serde_json::Value {
    serde_json::json!({
        "profile": profile_name(p.profile),
        "material_bounds": p.material_bounds,
        "extended_occurrence_positions": occ
    })
}
fn print(v: &impl serde::Serialize) -> R<()> {
    println!("{}", serde_json::to_string(v)?);
    Ok(())
}
fn file(p: &Path) -> R<BufReader<std::fs::File>> {
    Ok(BufReader::new(std::fs::File::open(p)?))
}
fn extension(p: &Path) -> String {
    p.extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}
fn query_error(e: query::QueryError) -> Error {
    match e {
        query::QueryError::Unsupported(reason) => Error::Unsupported(reason),
        query::QueryError::Cancelled => Error::Cancelled,
        query::QueryError::StaleCursor | query::QueryError::CursorQueryMismatch => {
            Error::StaleCursor
        }
        _ => Error::Invalid(e.to_string()),
    }
}

fn print_page(page: query::Page) -> R<()> {
    let next = page.next.map(|cursor| cursor.encode()).transpose()?;
    print(&serde_json::json!({"ids":page.ids,"next":next,"exact_total":page.exact_total}))
}

/// CLI syntax constructs the canonical model; it is not a second public
/// query or transport schema. Rust callers use the complete ChessDB API.
fn search_options<'a>(args: &[&'a str]) -> R<(query::Query, usize, Option<&'a str>, bool)> {
    use query::{
        Expr, MetadataAtom as M, PlayerSide, RatingKind, RecordAtom as A, Sort, TextField as F,
    };
    let mut expression = Expr::True;
    let mut size = 25;
    let mut cursor = None;
    let mut count = false;
    let mut sort = Sort::Id;
    let mut it = args.iter().copied();
    let text_atom = |field, value: &str| {
        Expr::atom(A::Metadata(M::Text {
            field,
            mode: text::TextMatch::Contains,
            value: value.into(),
        }))
    };
    while let Some(flag) = it.next() {
        let atom = match flag {
            "--count" => {
                count = true;
                continue;
            }
            "--limit" => {
                size = it.next().ok_or("missing page limit")?.parse()?;
                continue;
            }
            "--cursor" => {
                cursor = Some(it.next().ok_or("missing cursor file")?);
                continue;
            }
            "--sort" => {
                sort = match it.next().ok_or("missing sort")? {
                    "id" => Sort::Id,
                    "year" => Sort::YearDescending,
                    "strongest" => Sort::StrongestDescending,
                    _ => return Err("unknown sort".into()),
                };
                continue;
            }
            "--player" => {
                let value = it.next().ok_or("missing player")?;
                text_atom(F::White, value).or(text_atom(F::Black, value))
            }
            "--event" => text_atom(F::Event, it.next().ok_or("missing event")?),
            "--date" => Expr::atom(A::Metadata(M::Date(
                it.next().ok_or("missing date range")?.parse()?,
            ))),
            "--eco" => Expr::atom(A::Metadata(M::EcoRange(
                it.next().ok_or("missing ECO range")?.parse()?,
            ))),
            "--elo" => {
                let range = parse::parse_range(it.next().ok_or("missing Elo range")?)?;
                let min = range.from.map(u32::try_from).transpose()?;
                let max = range.to.map(u32::try_from).transpose()?;
                let a = |side| {
                    Expr::atom(A::Metadata(M::Rating {
                        side,
                        kind: RatingKind::ELO,
                        min,
                        max,
                    }))
                };
                a(PlayerSide::White).and(a(PlayerSide::Black))
            }
            _ => return Err(format!("unknown search option: {flag}").into()),
        };
        expression = expression.and(atom);
    }
    let q = query::Query::new(expression).with_sort(sort);
    q.validate()?;
    query::PageRequest::new(size)?;
    Ok((q, size, cursor, count))
}

fn run() -> R<()> {
    let a: Vec<_> = std::env::args_os().skip(1).collect();
    let cmd = a.first().and_then(|s| s.to_str()).unwrap_or("--help");
    let arg = |i: usize| -> R<&str> {
        Ok(a.get(i)
            .ok_or("missing argument")?
            .to_str()
            .ok_or("non-UTF8 argument")?)
    };
    let path = |i: usize| -> R<PathBuf> { Ok(PathBuf::from(a.get(i).ok_or("missing path")?)) };
    let opt = |i: usize, d: &str| -> R<String> {
        Ok(a.get(i)
            .map(|s| s.to_str().ok_or("non-UTF8 argument"))
            .transpose()?
            .unwrap_or(d)
            .to_owned())
    };
    let limit = |i: usize| -> R<u32> { Ok(opt(i, "25")?.parse()?) };
    let options = NativeOptions::default();
    let c = Cancel::default();
    match cmd {
        "--help" | "-h" => {
            help();
            return Ok(());
        }
        "--version" | "-V" => {
            println!("plybyte {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        "contract" => {
            let (a, b, c) = NativeDatabase::runtime_version();
            println!(
                "PlyByte {}; semantic contract v{CONTRACT_VERSION}; format revision {FORMAT_REVISION}; index version {INDEX_VERSION}; native LMDB {a}.{b}.{c}",
                env!("CARGO_PKG_VERSION")
            );
            return Ok(());
        }
        "native-summary" => {
            native_summary(&path(1)?)?;
            return Ok(());
        }
        "create" => {
            let mat = a.iter().skip(2).any(|x| x == "--material-bounds");
            let name = a
                .get(2)
                .and_then(|x| x.to_str())
                .filter(|x| !x.starts_with("--"))
                .unwrap_or("balanced");
            let db = NativeDatabase::create(&path(1)?, parse_profile(name, mat)?, options)?;
            print(&db.snapshot_id()?)?;
            db.close();
            return Ok(());
        }
        _ => {}
    }
    let p = path(1)?;
    let db = if matches!(
        cmd,
        "get"
            | "search"
            | "fragment"
            | "opening"
            | "stats"
            | "verify"
            | "export"
            | "compact"
            | "prepare-profile-copy"
    ) || cmd == "profile" && a.len() == 2
    {
        NativeDatabase::open_read_only(&p, options)?
    } else {
        NativeDatabase::open(&p, options)?
    };
    match cmd {
        "import" => {
            let source = path(2)?;
            if matches!(extension(&source).as_str(), "cbh" | "2cbh") {
                print(&import_cb(&db, &source, &c)?)?;
            } else {
                let report = match extension(&source).as_str() {
                    "pgn" => db.import_pgn(file(&source)?, 128, &c)?,
                    "jsonl" => db.import_records(file(&source)?, 128, &c)?,
                    _ => return Err("unsupported input extension".into()),
                };
                print(
                    &serde_json::json!({"committed":report.committed,"snapshot":report.snapshot}),
                )?;
            }
        }
        "get" => print(&db.read(&c, |s| {
            s.record(GameId(
                arg(2)
                    .map_err(|e| Error::Invalid(e.to_string()))?
                    .parse()
                    .map_err(|_| Error::Invalid("game ID".into()))?,
            ))
        })?)?,
        "search" => {
            let args = a[2..]
                .iter()
                .map(|x| x.to_str().ok_or("non-UTF8 search option"))
                .collect::<std::result::Result<Vec<_>, _>>()?;
            let (q, size, cursor, count) = search_options(&args)?;
            let page = db.read(&c, |s| {
                let mut req = query::PageRequest::new(size).map_err(query_error)?;
                if count {
                    req = req.with_total();
                }
                if let Some(path) = cursor {
                    let input = std::fs::File::open(path).map_err(|e| Error::Io(e.to_string()))?;
                    if input
                        .metadata()
                        .map_err(|e| Error::Io(e.to_string()))?
                        .len()
                        > (query::CURSOR_WIRE_MAX_BYTES as u64) * 4 + 1024
                    {
                        return Err(Error::Invalid("cursor file too large".into()));
                    }
                    let token: Vec<u8> = serde_json::from_reader(std::io::Read::take(
                        input,
                        (query::CURSOR_WIRE_MAX_BYTES as u64) * 4 + 1025,
                    ))
                    .map_err(|e| Error::Invalid(e.to_string()))?;
                    req = req.after(
                        query::Cursor::decode(&token, s.id(), &q, None).map_err(query_error)?,
                    );
                }
                query::QueryPages::page(s, &q, &req, query::Cancellation::default())
            })?;
            print_page(page)?;
        }
        "fragment" => {
            let window = query::Window::new(
                opt(3, "1")?.parse()?,
                opt(4, "40")?.parse()?,
                1,
                MoveNumbering::Fen,
                query::VariationScope::AllVariations,
            )?;
            let condition = query::FragmentCondition::new(parse::parse_fragment(arg(2)?)?);
            let position = query::PositionSearch::new(
                query::Expr::atom(query::BoardAtom::Fragment(condition)),
                window,
            )?;
            let q = query::Query::new(query::Expr::atom(query::RecordAtom::Exists(position)));
            let req = query::PageRequest::new(limit(5)? as usize)?.with_total();
            print_page(db.read(&c, |s| {
                query::QueryPages::page(s, &q, &req, query::Cancellation::default())
            })?)?;
        }
        "opening" => {
            let start = if a.len() > 2 {
                Start::Fen {
                    fen: arg(2)?.into(),
                    chess960: false,
                }
            } else {
                Start::Standard
            };
            let target = query::ExactPosition::from_board(&start.board()?);
            let q = query::Query::new(query::Expr::True);
            let stats = db.read(&c, |s| s.shared_opening_statistics(&q, &target))?;
            let rows:Vec<_>=stats.continuations.iter().map(|(mv,v)| serde_json::json!({
                "next":mv,"count":v.count,"white_wins":v.white_wins,"black_wins":v.black_wins,
                "draws":v.draws,"both_lost":v.both_lost,"unfinished":v.unfinished,"unscored":v.unscored,
                "rating_sum":v.rating_sum,"rating_count":v.rating_count
            })).collect();
            print(
                &serde_json::json!({"snapshot":stats.snapshot,"total":stats.total,"continuations":rows}),
            )?;
        }
        "replace" => {
            let r = serde_json::from_reader(file(&path(2)?)?)?;
            let (sid, _) = db.commit(db.snapshot_id()?, vec![Mutation::ReplaceRecord(r)], &c)?;
            print(&sid)?;
        }
        "delete" => {
            let (sid, _) = db.commit(
                db.snapshot_id()?,
                vec![Mutation::Delete(GameId(arg(2)?.parse()?))],
                &c,
            )?;
            print(&sid)?;
        }
        "profile" => {
            if a.len() > 2 {
                let mat = a.iter().skip(2).any(|x| x == "--material-bounds");
                let name = a
                    .get(2)
                    .and_then(|x| x.to_str())
                    .filter(|x| !x.starts_with("--"))
                    .ok_or("missing profile name")?;
                db.set_profile(db.snapshot_id()?, parse_profile(name, mat)?, &c)?;
            }
            print(&db.read(&c, |s| {
                Ok(profile_json(
                    s.profile()?,
                    s.extended_occurrence_positions()?,
                ))
            })?)?;
        }
        "prepare-profile-copy" => {
            let mat = a.iter().skip(3).any(|x| x == "--material-bounds");
            let name = a
                .get(3)
                .and_then(|x| x.to_str())
                .filter(|x| !x.starts_with("--"))
                .unwrap_or("balanced");
            print(&db.prepare_profile_copy(
                db.snapshot_id()?,
                &path(2)?,
                parse_profile(name, mat)?,
                options,
                &c,
            )?)?;
        }
        "opening-cache" => {
            if a.len() > 2 {
                let starts: Vec<Start> = if arg(2)? == "clear" {
                    vec![]
                } else {
                    serde_json::from_reader(file(&path(2)?)?)?
                };
                db.configure_opening_cache(db.snapshot_id()?, &starts, &c)?;
            }
            print(&serde_json::json!({"positions":db.read(&c,|s|s.opening_cache_count())?}))?;
        }
        "rebuild-profile" => print(&db.rebuild_profile(db.snapshot_id()?, &c)?)?,
        "reclaim-names" => {
            let (sid, r) = db.reclaim_dictionary(db.snapshot_id()?, &c)?;
            println!("{sid:?} {r:?}");
        }
        "verify" => print(&serde_json::json!({"verified":db.read(&c,|s|s.verify())?}))?,
        "compact" => print(&serde_json::json!({"bytes":db.compact_copy(&path(2)?)?}))?,
        "stats" => {
            let caps = db.capabilities(&c)?;
            let result = db.read(&c, |s| {
                Ok(serde_json::json!({
                    "snapshot": s.id(),
                    "records": s.count()?,
                    "format_revision": caps.format_revision,
                    "index_version": caps.index_version,
                    "profile": profile_json(s.profile()?, s.extended_occurrence_positions()?),
                    "tables": s.table_bytes()?,
                    "opening_cache_positions": s.opening_cache_count()?,
                    "allocated_bytes": db.allocated_bytes()
                }))
            })?;
            print(&result)?;
        }
        "export" => {
            let dest = path(2)?;
            let ext = extension(&dest);
            if ext != "pgn" && ext != "jsonl" {
                return Err("export extension must be pgn or jsonl".into());
            }
            let f = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&dest)?;
            let mut out = BufWriter::new(f);
            let result = db
                .read(&c, |s| {
                    if ext == "pgn" {
                        s.export_pgn(&mut out)
                    } else {
                        s.export_records(&mut out)
                    }
                })
                .and_then(|()| out.flush().map_err(|e| Error::Io(e.to_string())));
            drop(out);
            if let Err(e) = result {
                let _ = std::fs::remove_file(&dest);
                return Err(e.into());
            }
        }
        _ => return Err(format!("unknown command: {cmd}").into()),
    }
    db.close();
    Ok(())
}
#[cfg(feature = "cbvault")]
fn import_cb(db: &NativeDatabase, p: &Path, c: &Cancel) -> R<serde_json::Value> {
    Ok(serde_json::to_value(
        plybyte::native_import::import_chessbase(
            db,
            p,
            records::Eligibility::GamesAndAnalysis,
            128,
            c,
        )?,
    )?)
}
#[cfg(not(feature = "cbvault"))]
fn import_cb(_: &NativeDatabase, _: &Path, _: &Cancel) -> R<serde_json::Value> {
    Err("ChessBase import requires cbvault feature".into())
}
#[cfg(feature = "cbvault")]
fn native_summary(path: &Path) -> R<()> {
    let r = plybyte::cbvault_bridge::stream_mainlines(path, false, &Cancel::default(), |_| Ok(()))?;
    println!(
        "games={} plies={} skipped_non_games={}",
        r.games, r.plies, r.skipped_non_games
    );
    Ok(())
}
#[cfg(not(feature = "cbvault"))]
fn native_summary(_: &Path) -> R<()> {
    Err("native-summary requires cbvault feature".into())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("plybyte: {e}");
            ExitCode::FAILURE
        }
    }
}
