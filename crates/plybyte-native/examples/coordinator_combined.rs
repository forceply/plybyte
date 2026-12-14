//! Same-fixture integration screen, research only. Never changes normal APIs.
use chessdb::{query as q, MoveNumbering};
use chessdb_exec::query::ExplorerOutput;
use gigachess::{Board, Move};
use plybyte_core::{Cancel, GameId, Start};
use plybyte_native::{IndexOptions, NativeDatabase, NativeOptions};
use serde_json::{json, Value};
use std::{
    path::Path,
    time::{Duration, Instant},
};

fn options() -> NativeOptions {
    NativeOptions {
        max_read_age: Duration::from_secs(900),
        ..Default::default()
    }
}
fn e4() -> Start {
    Start::Fen {
        fen: "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into(),
        chess960: false,
    }
}
fn setup(source: &Path, dir: &Path) {
    let c = Cancel::default();
    let opts = options();
    let src = NativeDatabase::open_read_only(source, opts).unwrap();
    let count = src.read(&c, |s| s.verify()).unwrap();
    let compact = dir.join("compact.pb");
    let compact_bytes = src.compact_copy(&compact).unwrap();
    let hybrid_raw = dir.join("hybrid-build.pb");
    src.compact_copy(&hybrid_raw).unwrap();
    let h = NativeDatabase::open(&hybrid_raw, opts).unwrap();
    let t = Instant::now();
    let sid = h
        .configure_research_hybrid_auto(h.snapshot_id().unwrap(), &[Start::Standard, e4()], 512, &c)
        .unwrap();
    let position_build_ns = t.elapsed().as_nanos() as u64;
    let t = Instant::now();
    h.configure_research_metadata(sid, &c).unwrap();
    let metadata_build_ns = t.elapsed().as_nanos() as u64;
    let hot_keys = h
        .read(&c, |s| {
            assert_eq!(s.verify()?, count);
            assert_eq!(s.verify_research_hybrid()?, count);
            assert_eq!(s.verify_research_metadata()?, count);
            s.research_hybrid_hot_count()
        })
        .unwrap();
    let hybrid = dir.join("hybrid.pb");
    let hybrid_bytes = h.compact_copy(&hybrid).unwrap();
    h.close();
    let reference_raw = dir.join("reference-build.pb");
    let t = Instant::now();
    src.prepare_indexed_copy(
        src.snapshot_id().unwrap(),
        &reference_raw,
        IndexOptions::REFERENCE,
        opts,
        &c,
    )
    .unwrap();
    let reference_build_ns = t.elapsed().as_nanos() as u64;
    src.close();
    let r = NativeDatabase::open_read_only(&reference_raw, opts).unwrap();
    let reference_bytes = r.compact_copy(&dir.join("reference.pb")).unwrap();
    r.close();
    for name in ["compact.pb", "hybrid.pb", "reference.pb"] {
        let db = NativeDatabase::open_read_only(&dir.join(name), opts).unwrap();
        db.read(&c, |s| {
            assert_eq!(s.verify()?, count);
            if name == "hybrid.pb" {
                assert_eq!(s.verify_research_hybrid()?, count);
                assert_eq!(s.verify_research_metadata()?, count);
            }
            Ok(())
        })
        .unwrap();
        db.close();
    }
    println!(
        "{}",
        json!({"records":count,"compact_bytes":compact_bytes,"hybrid_bytes":hybrid_bytes,
        "reference_bytes":reference_bytes,"hot_keys":hot_keys,"position_build_ns":position_build_ns,
        "metadata_build_ns":metadata_build_ns,"reference_build_including_copy_verify_ns":reference_build_ns})
    );
}
fn exact(b: &Board, scope: q::VariationScope, last: u16, persist: u16) -> q::Expr<q::RecordAtom> {
    q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Exact(q::ExactPosition::from_board(b))),
            q::Window::new(1, last, persist, MoveNumbering::Fen, scope).unwrap(),
        )
        .unwrap(),
    ))
}
fn page_signature(p: &q::Page) -> Value {
    json!([
        p.ids.iter().map(|id| id.0).collect::<Vec<_>>(),
        p.exact_total,
        p.next.is_some()
    ])
}
fn explorer_signature(p: &chessdb_exec::query::ExplorerPage) -> Value {
    json!([
        p.total,
        format!("{:?}", p.continuations),
        p.rows
            .iter()
            .map(|r| (r.id.0, r.ply, r.next))
            .collect::<Vec<_>>(),
        page_signature(&p.page)
    ])
}
fn measure(path: &Path, hybrid: bool, audit: bool) {
    let c = Cancel::default();
    let t = Instant::now();
    let db = NativeDatabase::open_read_only(path, options()).unwrap();
    let open_ns = t.elapsed().as_nanos() as u64;
    let (early, middle, terminal) = db
        .read(&c, |s| {
            let v = s.mainline(GameId(1))?;
            let mut b = v.start().board()?;
            let mut early = b;
            let mut middle = b;
            for (i, w) in v.moves().enumerate() {
                b.play(Move::from_word(w)).unwrap();
                if i == 0 {
                    early = b;
                }
                if i == v.len() / 2 {
                    middle = b;
                }
            }
            Ok((early, middle, b))
        })
        .unwrap();
    let root = Board::startpos();
    let absent = Start::Fen {
        fen: "8/8/8/8/8/8/4k3/K7 w - - 0 1".into(),
        chess960: false,
    }
    .board()
    .unwrap();
    let m = q::VariationScope::Mainline;
    let v = q::VariationScope::AllVariations;
    let early_q = exact(&early, m, 65535, 1);
    let middle_q = exact(&middle, m, 65535, 1);
    let event = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
        field: q::TextField::Event,
        mode: chessdb::text::TextMatch::Exact,
        value: "Event07".into(),
    }));
    let elo = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Rating {
        side: chessdb::metadata::PlayerSide::White,
        kind: q::RatingKind::ELO,
        min: Some(2400),
        max: Some(2450),
    }));
    let cases = [
        ("all", q::Expr::True),
        ("root", exact(&root, m, 65535, 1)),
        ("early", early_q.clone()),
        ("middle", middle_q.clone()),
        ("terminal", exact(&terminal, m, 65535, 1)),
        ("absent", exact(&absent, m, 65535, 1)),
        ("all-branches", exact(&middle, v, 65535, 1)),
        ("window", exact(&middle, v, 5, 1)),
        ("persistence", exact(&middle, v, 65535, 2)),
        ("combined", middle_q.clone().and(event.clone())),
        ("event", event.clone()),
        ("rating", elo.clone()),
        ("metadata-and", elo.and(event.clone())),
        ("negative", middle_q.clone().negate()),
        ("or", middle_q.clone().or(event.clone())),
        ("nested-and", early_q.and(middle_q)),
    ];
    let mut results = Vec::new();
    for (name, expr) in cases {
        let query = q::Query::new(expr);
        let req = q::PageRequest::new(25).unwrap().with_total();
        let row = db
            .read(&c, |s| {
                let t = Instant::now();
                let p = if hybrid {
                    s.shared_query_page_hybrid_screen(&query, &req)?
                } else {
                    s.shared_query_page_measured(&query, &req)?
                };
                let elapsed_ns = t.elapsed().as_nanos() as u64;
                let mut next = Value::Null;
                if audit {
                    if let Some(cursor) = p.page.next.clone() {
                        let req2 = req.clone().after(cursor);
                        let page = if hybrid {
                            s.shared_query_page_hybrid_screen(&query, &req2)?
                        } else {
                            s.shared_query_page_measured(&query, &req2)?
                        };
                        next = page_signature(&page.page);
                    }
                }
                Ok(
                    json!({"case":name,"elapsed_ns":elapsed_ns,"signature":page_signature(&p.page),
                "next":next,"replayed":p.diagnostics.replayed_records}),
                )
            })
            .unwrap();
        results.push(row);
    }
    for (label, b) in [
        ("root", root),
        ("early", early),
        ("middle", middle),
        ("absent", absent),
    ] {
        for filtered in [false, true] {
            let query = q::Query::new(if filtered {
                event.clone()
            } else {
                q::Expr::True
            })
            .with_sort(q::Sort::StrongestDescending);
            let target = q::ExactPosition::from_board(&b);
            let req = q::PageRequest::new(25).unwrap().with_total();
            let name = format!(
                "explorer-{label}-{}",
                if filtered { "event" } else { "all" }
            );
            let row=db.read(&c,|s|{
                let t=Instant::now();
                let p=if hybrid{s.shared_opening_hybrid_screen(&query,&target,&req,ExplorerOutput::Combined)?.0}else{s.shared_opening_page(&query,&target,&req)?};
                let elapsed_ns=t.elapsed().as_nanos() as u64;
                let mut next=Value::Null;
                if audit {
                    if let Some(cursor)=p.page.next.clone(){
                        let req2=req.clone().after(cursor);
                        let page=if hybrid{s.shared_opening_hybrid_screen(&query,&target,&req2,ExplorerOutput::Combined)?.0}else{s.shared_opening_page(&query,&target,&req2)?};
                        next=explorer_signature(&page);
                    }
                }
                Ok(json!({"case":name,"elapsed_ns":elapsed_ns,"signature":explorer_signature(&p),"next":next}))
            }).unwrap();
            results.push(row);
        }
    }
    db.close();
    println!("{}", json!({"open_ns":open_ns,"rows":results}));
}
fn main() {
    let a: Vec<_> = std::env::args().collect();
    if a[1] == "setup" {
        assert_eq!(a.len(), 4);
        setup(Path::new(&a[2]), Path::new(&a[3]));
    } else {
        assert_eq!(a[1], "measure");
        assert!(a.len() == 4 || a.len() == 5);
        measure(
            Path::new(&a[2]),
            a[3] == "hybrid",
            a.get(4).is_some_and(|x| x == "audit"),
        );
    }
}
