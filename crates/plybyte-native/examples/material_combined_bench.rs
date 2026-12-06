//! Qualification harness: combined material and position execution, and
//! durable maintenance of the existing summary-bearing native file.
use plybyte_core::*;
use plybyte_index_lab::{
    advanced::{parse_fragment, records::Ending, CompiledFragment, FragmentQuery},
    material_experiment::*,
};
use plybyte_native::{unified_api::UnifiedLab, Mutation, NativeDatabase, NativeOptions};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant},
};

type Any<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Default)]
struct Identity {
    digest: Sha256,
    records: u64,
    material: u64,
    positions: u64,
}
impl Identity {
    fn add(&mut self, id: GameId, m: &[Hit], p: &[Hit]) {
        self.records += 1;
        self.digest.update(id.0.to_le_bytes());
        for (tag, hs) in [(0u8, m), (1u8, p)] {
            self.digest.update([tag]);
            self.digest.update((hs.len() as u64).to_le_bytes());
            for h in hs {
                self.digest.update(h.ply.to_le_bytes());
                self.digest
                    .update(h.next.map_or(65536, u32::from).to_le_bytes());
                self.digest.update((h.variation.len() as u64).to_le_bytes());
                for v in &h.variation {
                    self.digest.update(v.to_le_bytes());
                }
            }
        }
        self.material += m.len() as u64;
        self.positions += p.len() as u64;
    }
    fn finish(self) -> Value {
        json!({"records":self.records,"material":self.material,"position":self.positions,"sha256":format!("{:x}",self.digest.finalize())})
    }
}
fn rook() -> MaterialQuery {
    let s = SideMaterial {
        queens: Some(Count::exactly(0)),
        rooks: Some(Count::exactly(1)),
        minors: Some(Count::exactly(0)),
        ..Default::default()
    };
    MaterialQuery {
        white: s,
        black: s,
        ..Default::default()
    }
}
fn predicate_pawns(n: i8) -> MaterialQuery {
    MaterialQuery {
        white: SideMaterial {
            pawns: Some(Count::exactly(n)),
            ..Default::default()
        },
        ..Default::default()
    }
}
fn filter() -> Filter {
    Filter::EloBoth {
        min: 2200,
        max: u16::MAX,
    }
}
#[allow(clippy::too_many_arguments)]
fn comparison(
    lab: &UnifiedLab,
    c: &Cancel,
    name: &str,
    m: MaterialQuery,
    f: FragmentQuery,
    filter: Filter,
    ending: Option<Ending>,
    repeats: usize,
) -> Any<Value> {
    let m = CompiledMaterial::new(m)?;
    let p = CompiledFragment::new(f.clone())?;
    let ends: Vec<_> = ending.into_iter().collect();
    let mut baseline = None;
    let mut rows = vec![];
    for arm in 0..3 {
        let mut samples = vec![];
        let mut receipt = None;
        for _ in 0..repeats + 1 {
            let t = Instant::now();
            let (id,work)=lab.read_with_cancel(c,|s,c|{
                let mut identity=Identity::default();
                if arm==0 {
                    let mut material=BTreeMap::new();
                    let dm=s.material_visit_experimental(&m,&filter,records::RecordScope::Games,Occurrences::All,Plan::Auto,false,c,|id,hs|{material.insert(id,hs);Ok(())})?;
                    let dp=s.fragment_visit(&p,&filter,&ends,Occurrences::All,true,c,|id,hs|{
                        if let Some(ms)=material.remove(&id){identity.add(id,&ms,&hs);}
                        Ok(())
                    })?;
                    Ok((identity.finish(),json!({"candidates":dm.candidates+dp.candidates,"bodies":dm.bodies+dp.bodies,"positions":dm.work.positions_tested+dp.work.positions_tested,"moves":dm.work.moves_replayed+dp.work.moves_replayed})))
                }else{
                    let d=s.combined_material_visit_experimental(&m,&f,ending,&filter,records::RecordScope::Games,if arm==1{Plan::Replay}else{Plan::Auto},1,false,c,|id,h|{
                        identity.add(id,&h.material,&h.position);Ok(())
                    })?;
                    Ok((identity.finish(),json!({"candidates":d.candidates,"bodies":d.bodies,"positions":d.work.positions_tested,"moves":d.work.moves_replayed,"summaries":d.summaries,"planner_sampled":d.planner_sampled,"planner_possible":d.planner_possible})))
                }
            })?;
            let ns = t.elapsed().as_nanos() as u64;
            if let Some(e) = &baseline {
                assert_eq!(e, &id, "{name} arm {arm}");
            } else {
                baseline = Some(id.clone());
            }
            receipt = Some(work);
            samples.push(ns);
        }
        samples.remove(0);
        rows.push(json!({"arm":(["separate_auto","fused_replay","fused_auto"][arm]),"ns":samples,"work":receipt}));
    }
    Ok(json!({"case":name,"identity":baseline,"arms":rows}))
}
fn mutation_bench(path: &Path, c: &Cancel) -> Any<Value> {
    let db = NativeDatabase::open(
        path,
        NativeOptions {
            map_bytes: 32usize * 1024 * 1024 * 1024,
            max_read_age: Duration::from_secs(1800),
        },
    )?;
    let before = db.read(c, |s| s.count())?;
    let mut games = vec![];
    pgn::read_pgn(&b"[Event \"P3 material mutation qualification\"]\n[Result \"*\"]\n\n1. e4 e5 2. Nf3 Nc6 *\n\n[Event \"P3 material mutation qualification\"]\n[SetUp \"1\"]\n[FEN \"4k3/P7/8/8/8/8/8/4K3 w - - 0 1\"]\n[Result \"*\"]\n\n1. a8=N (1. a8=Q+) *\n"[..],c,|g|{games.push(g);Ok(())})?;
    assert_eq!(games.len(), 2);
    let mut rows = vec![];
    for _ in 0..10 {
        let expected = db.snapshot_id()?;
        let t = Instant::now();
        let (_, ids) = db.commit(expected, vec![Mutation::Insert(games[0].clone())], c)?;
        let insert = t.elapsed().as_nanos() as u64;
        let id = ids[0];
        let mut g = db.read(c, |s| s.game(id))?;
        g.header.white_elo = Some(2200);
        let expected = db.snapshot_id()?;
        let t = Instant::now();
        db.commit(expected, vec![Mutation::Replace(g.clone())], c)?;
        let metadata = t.elapsed().as_nanos() as u64;
        g.line.moves[0]
            .annotation
            .after
            .push("Qualification".into());
        let expected = db.snapshot_id()?;
        let t = Instant::now();
        db.commit(expected, vec![Mutation::Replace(g)], c)?;
        let annotation = t.elapsed().as_nanos() as u64;
        let mut g = games[1].clone();
        g.header.id = id;
        let expected = db.snapshot_id()?;
        let t = Instant::now();
        db.commit(expected, vec![Mutation::Replace(g.clone())], c)?;
        let replace = t.elapsed().as_nanos() as u64;
        assert_eq!(db.read(c, |s| s.game(id))?.line, g.line);
        let expected = db.snapshot_id()?;
        let t = Instant::now();
        db.commit(expected, vec![Mutation::Delete(id)], c)?;
        let delete = t.elapsed().as_nanos() as u64;
        assert_eq!(db.read(c, |s| s.count())?, before);
        rows.push(json!({"insert_ns":insert,"metadata_ns":metadata,"annotation_ns":annotation,"body_replace_ns":replace,"delete_ns":delete}));
    }
    db.close();
    Ok(json!({"records":before,"cycles":rows}))
}
fn pawn_summary_bench(lab: &UnifiedLab, c: &Cancel) -> Any<Value> {
    use plybyte_index_lab::material_experiment::pawn_summary::PawnPossibility;
    let mut sidecar = Vec::new();
    let t = Instant::now();
    lab.read_with_cancel(c, |s, c| {
        s.material_pawn_possibilities(c, |id, mask| {
            sidecar.push((id, mask));
            Ok(())
        })
    })?;
    let build_ns = t.elapsed().as_nanos() as u64;
    let mut rows = vec![];
    for (name, flags) in [
        (
            "passed_not_doubled",
            PawnFlags {
                passed: Some(true),
                doubled: Some(false),
                ..Default::default()
            },
        ),
        (
            "backward",
            PawnFlags {
                backward: Some(true),
                ..Default::default()
            },
        ),
        (
            "not_isolated",
            PawnFlags {
                isolated: Some(false),
                ..Default::default()
            },
        ),
        (
            "doubled",
            PawnFlags {
                doubled: Some(true),
                ..Default::default()
            },
        ),
        (
            "not_connected",
            PawnFlags {
                connected: Some(false),
                ..Default::default()
            },
        ),
    ] {
        let q = CompiledMaterial::new(MaterialQuery {
            white: SideMaterial {
                pawn_flags: flags,
                ..Default::default()
            },
            length: 3,
            ..Default::default()
        })?;
        let t = Instant::now();
        let possible = sidecar
            .iter()
            .filter(|(_, m)| m.possible(q.query()))
            .count();
        let scan_ns = t.elapsed().as_nanos() as u64;
        let d = lab.read_with_cancel(c, |s, c| {
            s.material_visit_experimental(
                &q,
                &Filter::All,
                records::RecordScope::Games,
                Occurrences::FirstPerGame,
                Plan::Replay,
                false,
                c,
                |id, _| {
                    let i = sidecar
                        .binary_search_by_key(&id, |(id, _)| *id)
                        .expect("sidecar coverage");
                    assert!(
                        sidecar[i].1.possible(q.query()),
                        "false negative {name} {id:?}"
                    );
                    Ok(())
                },
            )
        })?;
        rows.push(json!({"case":name,"possible":possible,"actual":d.matches,"scan_ns":scan_ns}));
    }
    Ok(
        json!({"records":sidecar.len(),"logical_bytes":sidecar.len()*PawnPossibility::LOGICAL_BYTES,"memory_capacity_bytes":sidecar.capacity()*std::mem::size_of_val(&sidecar[0]),"build_ns":build_ns,"rows":rows}),
    )
}
fn main() -> Any<()> {
    let args: Vec<_> = std::env::args().collect();
    assert!(args.len() == 3 || (args.len() == 4 && args[3] == "--fixture"));
    let path = Path::new(&args[1]);
    let c = Cancel::default();
    if args.len() == 4 {
        let db = NativeDatabase::create(
            path,
            plybyte_native::IndexOptions::PERSONAL,
            NativeOptions {
                map_bytes: 64 * 1024 * 1024,
                max_read_age: Duration::from_secs(30),
            },
        )?;
        let imported = db
            .import_pgn(
                std::io::Cursor::new(include_bytes!(
                    "../../../benchmarks/lmdb-qualification/material-fixture.pgn"
                )),
                4,
                &c,
            )
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(imported.committed, 14);
        db.close();
    }
    let lab = UnifiedLab::open_configured(
        path,
        None,
        true,
        32usize * 1024 * 1024 * 1024,
        Duration::from_secs(1800),
    )?;
    let games = lab.read_with_cancel(&c, |s, _| s.count())?;
    let reps = if args[2] == "smoke" { 5 } else { 3 };
    let mut rows = vec![];
    for (name, m, text, scope, last, length, filter, ending) in [
        (
            "independent_rook_Nf3",
            rook(),
            "Nf3",
            Scope::Mainline,
            40,
            1,
            Filter::All,
            None,
        ),
        (
            "metadata_ending_rook",
            rook(),
            "Nf3",
            Scope::Mainline,
            40,
            1,
            filter(),
            Some(Ending::Other),
        ),
        (
            "short_persistence",
            predicate_pawns(8),
            "Pe4",
            Scope::Mainline,
            4,
            3,
            filter(),
            None,
        ),
        (
            "variation_rook",
            rook(),
            "Nf3",
            Scope::AllVariations,
            40,
            2,
            filter(),
            None,
        ),
    ] {
        let f = FragmentQuery {
            look_for: parse_fragment(text)?,
            scope,
            last,
            length,
            ..Default::default()
        };
        rows.push(comparison(&lab, &c, name, m, f, filter, ending, reps)?);
    }
    let pawn_summary = pawn_summary_bench(&lab, &c)?;
    lab.close();
    let mutations = mutation_bench(path, &c)?;
    println!(
        "{}",
        json!({"complete":true,"games":games,"rows":rows,"mutation":mutations,"pawn_summary":pawn_summary})
    );
    Ok(())
}
