//! Experimental native LMDB input. Shared game codec and GigaChess/P3 traversal.
//! No LMDB FFI in this executable; the two C generations run separately.
use plybyte_conformance::{
    aggregate, canonical::read_records, fixtures::semantic_games, position_hits, query,
};
use plybyte_core::*;
use plybyte_index_lab::Index;
use plybyte_transactional_experiments as p1;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{BufReader, BufWriter, Write},
    path::Path,
};
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn rec(w: &mut impl Write, k: &[u8], v: &[u8]) -> R<()> {
    w.write_all(&u32::try_from(k.len())?.to_le_bytes())?;
    w.write_all(&u32::try_from(v.len())?.to_le_bytes())?;
    w.write_all(k)?;
    w.write_all(v)?;
    Ok(())
}
fn writer(p: &Path, n: &str) -> R<BufWriter<File>> {
    Ok(BufWriter::new(File::create(p.join(format!("{n}.bin")))?))
}
fn hit(h: &Hit) -> [u8; 16] {
    let mut b = [0; 16];
    b[..8].copy_from_slice(&h.game.0.to_be_bytes());
    b[8..12].copy_from_slice(&h.ply.to_be_bytes());
    b[12..].copy_from_slice(&h.next.map_or(0, |v| u32::from(v) + 1).to_be_bytes());
    b
}
fn varint(mut n: u64, b: &mut Vec<u8>) {
    while n >= 128 {
        b.push((n as u8) | 128);
        n >>= 7;
    }
    b.push(n as u8);
}
fn getvar(b: &[u8], i: &mut usize) -> R<u64> {
    let mut v = 0u64;
    for shift in (0..=63).step_by(7) {
        let x = *b.get(*i).ok_or("short varint")?;
        *i += 1;
        v |= u64::from(x & 127) << shift;
        if x < 128 {
            return Ok(v);
        }
    }
    Err("varint overflow".into())
}
fn parts(g: &Game) -> R<(Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>)> {
    let full = p1::encode(g)?;
    let hlen = u32::from_le_bytes(full[4..8].try_into()?) as usize;
    let h = full[..8 + hlen].to_vec();
    let words = g.line.moves.iter().map(|n| n.word).collect::<Vec<_>>();
    let moves = bincode::serialize(&(&g.start, words))?;
    let off = h.len() + moves.len();
    if full.get(h.len()..off) != Some(moves.as_slice()) {
        return Err("PBX2 move partition mismatch".into());
    }
    let ann = full[off..].to_vec();
    if p1::decode(&[h.as_slice(), moves.as_slice(), ann.as_slice()].concat())? != *g {
        return Err("partition loss".into());
    }
    Ok((full, h, moves, ann))
}
fn main() -> R<()> {
    let a = std::env::args().skip(1).collect::<Vec<_>>();
    if a.len() != 2 && !(a.len() == 3 && a[2] == "representative") {
        return Err("usage: lmdb_fixture OUTPUT synthetic|canonical-jsonl".into());
    }
    let p = Path::new(&a[0]);
    fs::create_dir(p)?;
    let c = Cancel::default();
    let mut games = Vec::new();
    if a[1] == "synthetic" {
        games = semantic_games()?;
        games.sort_by_key(|g| g.header.id);
    } else {
        read_records(BufReader::new(File::open(&a[1])?), &c, |g| {
            games.push(g);
            Ok(())
        })?;
    }
    if a.len() == 3 {
        let mut last = games
            .last()
            .ok_or("empty representative corpus")?
            .header
            .id
            .0;
        for mut game in semantic_games()? {
            last += 1;
            game.header.id = GameId(last);
            // Explicit overflow-page case, not a claim about real corpus annotations.
            game.line
                .initial_comments
                .push("Long annotation — Ω ".repeat(512));
            games.push(game);
        }
    }
    if games.is_empty() {
        return Err("empty fixture".into());
    }
    if a[1] == "synthetic" || a.len() == 3 {
        // Bounded representative binding scenario, retaining all semantic fixtures.
        // The C physical probe below still receives the full representative corpus.
        let mut before = if a.len() == 3 {
            let tail = semantic_games()?.len();
            games
                .iter()
                .take(256)
                .chain(games.iter().skip(games.len() - tail))
                .cloned()
                .collect()
        } else {
            games.clone()
        };
        for (i, g) in before.iter_mut().enumerate() {
            g.header.id = GameId(i as u64 + 1);
        }
        let mut after = before.clone();
        after[0].header.event.name = Some("Cross-language edit — Ω".into());
        after[0]
            .line
            .initial_comments
            .push("Unicode annotated edit".into());
        let changed = after[0].clone();
        let deleted = after.remove(1).header.id;
        let mut queries = Vec::new();
        for q in plybyte_conformance::suite::standard_queries()
            .into_iter()
            .chain(
                plybyte_conformance::workload::professional_opening_queries(
                    &before.iter().collect::<Vec<_>>(),
                )
                .into_iter()
                .map(|(_, q)| q),
            )
        {
            let expected = |games: &[Game]| -> R<serde_json::Value> {
                let rows = query(games, &q, &c)?;
                let opening = if q.position.is_some() {
                    Some(aggregate(&rows).into_iter().collect::<Vec<_>>())
                } else {
                    None
                };
                Ok(serde_json::json!({"rows":rows,"opening":opening}))
            };
            queries.push(serde_json::json!({"before":expected(&before)?,"after":expected(&after)?,"query":q}));
        }
        // Expected occurrence identities from the common matcher on logical games,
        // independent of the database's storage/index implementation.
        use plybyte_index_lab::advanced::{parse_fragment, CompiledFragment, FragmentQuery, Work};
        let mut advanced = vec![];
        for (look, or, exclude, mirror, first, last, length, vars) in [
            ("Pe2", "", "", "", 1, 1, 1, false),
            ("Bh7", "", "", "hv", 1, 40, 1, false),
            ("", "Xc4 Xf4", "pe7", "v", 1, 10, 2, true),
            ("Pe4", "", "", "", 1, 5, 2, true),
        ] {
            let f = CompiledFragment::new(FragmentQuery {
                look_for: parse_fragment(look)?,
                either: parse_fragment(or)?,
                exclude: parse_fragment(exclude)?,
                horizontal: mirror.contains('h'),
                vertical: mirror.contains('v'),
                first,
                last,
                length,
                scope: if vars {
                    Scope::AllVariations
                } else {
                    Scope::Mainline
                },
                ..Default::default()
            })?;
            let expected = |games: &[Game]| -> R<serde_json::Value> {
                let mut rows = vec![];
                for g in games {
                    let mut hits = vec![];
                    f.visit_hits(g, Occurrences::All, &c, &mut Work::default(), |h| {
                        hits.push(h);
                        Ok(())
                    })?;
                    if !hits.is_empty() {
                        rows.push(serde_json::json!({"id":g.header.id,"hits":hits}));
                    }
                }
                Ok(serde_json::json!({"total":rows.len(),"rows":rows}))
            };
            advanced.push(serde_json::json!({"query":{"look":look,"or":or,"exclude":exclude,"mirror":mirror,"first":first,"last":last,"length":length,"variations":vars},"before":expected(&before)?,"after":expected(&after)?}));
        }
        let source = [7u8; 16];
        serde_json::to_writer(
            File::create(p.join("binding-scenario.json"))?,
            &serde_json::json!({"games":before,"after":after,"replace":changed,"delete":deleted,"queries":queries,"advanced":advanced,"source":source}),
        )?;
    }
    let mut mono = writer(p, "mono")?;
    let mut headers = writer(p, "headers")?;
    let mut moves = writer(p, "moves")?;
    let mut annotations = writer(p, "annotations")?;
    let mut all = writer(p, "all")?;
    let mut pos = BTreeMap::<[u8; 40], Vec<[u8; 16]>>::new();
    // For the portable annotated fixture, persist all-variation postings too.
    let mut vars = BTreeMap::<Vec<u8>, Vec<u8>>::new();
    let test_vars = a[1] == "synthetic" || a.len() == 3;
    for g in &games {
        let id = g.header.id.0.to_be_bytes();
        let (f, h, m, a) = parts(g)?;
        rec(&mut mono, &id, &f)?;
        rec(&mut headers, &id, &h)?;
        rec(&mut moves, &id, &m)?;
        rec(&mut annotations, &id, &a)?;
        Index::visit_game_positions(g, Scope::Mainline, &c, |k, h| {
            pos.entry(k).or_default().push(hit(&h));
            Ok(())
        })?;
        if test_vars {
            Index::visit_game_positions(g, Scope::AllVariations, &c, |k, h| {
                let mut key = k.to_vec();
                key.extend(hit(&h));
                for i in h.variation {
                    key.extend(i.to_be_bytes());
                }
                if vars.insert(key, vec![1]).is_some() {
                    return Err(Error::Corrupt("duplicate variation occurrence".into()));
                }
                Ok(())
            })?;
        }
    }
    for (k, v) in vars {
        rec(&mut all, &k, &v)?;
    }
    // Independent oracle: exact starts and opening aggregate for standard and
    // the first four distinct custom starts, using the same full input.
    let mut starts = vec![Start::Standard];
    for g in &games {
        if starts.len() >= 5 {
            break;
        }
        if !starts.contains(&g.start) {
            starts.push(g.start.clone());
        }
    }
    let mut expected = Vec::new();
    let mut probes = writer(p, "probes")?;
    for start in starts {
        let k = Index::compact_key(&start)?;
        let q = Query {
            filter: Filter::All,
            position: Some(PositionQuery {
                position: Position::Exact(start.clone()),
                scope: Scope::Mainline,
                occurrences: Occurrences::All,
            }),
            sort: Sort::Id,
        };
        let rows = query(&games, &q, &c)?;
        let mut hits = rows
            .iter()
            .flat_map(|r| r.hits.iter().map(hit))
            .collect::<Vec<_>>();
        hits.sort_unstable();
        let mut actual = pos.get(&k).cloned().unwrap_or_default();
        actual.sort_unstable();
        if actual != hits {
            return Err("independent position oracle mismatch".into());
        }
        let agg = aggregate(&rows).into_iter().collect::<Vec<_>>();
        // Actual native query probe: compare every returned occurrence.
        if !hits.is_empty() {
            rec(&mut probes, &k, &hits.concat())?;
        }
        if test_vars {
            let q = PositionQuery {
                position: Position::Exact(start),
                scope: Scope::AllVariations,
                occurrences: Occurrences::All,
            };
            for g in &games {
                let mut a = Vec::new();
                Index::visit_game_positions(g, Scope::AllVariations, &c, |key, h| {
                    if key == k {
                        a.push(h);
                    }
                    Ok(())
                })?;
                a.sort();
                let mut b = position_hits(g, &q, &c)?;
                b.sort();
                if a != b {
                    return Err("variation oracle mismatch".into());
                }
            }
        }
        expected.push(serde_json::json!({"key":k.to_vec(),"games":rows.len(),"occurrences":hits.len(),"opening":agg}));
    }
    let mut flat = writer(p, "flat")?;
    let mut dup = writer(p, "dup")?;
    let mut list = writer(p, "list")?;
    let mut occurrences = 0u64;
    for (k, mut hs) in pos {
        hs.sort_unstable();
        if hs.windows(2).any(|p| p[0] == p[1]) {
            return Err("duplicate hit".into());
        }
        let mut packed = Vec::new();
        let mut last = 0u64;
        for h in &hs {
            let mut key = k.to_vec();
            key.extend(h);
            rec(&mut flat, &key, &[1])?;
            rec(&mut dup, &k, h)?;
            let id = u64::from_be_bytes(h[..8].try_into()?);
            varint(id - last, &mut packed);
            last = id;
            varint(u32::from_be_bytes(h[8..12].try_into()?) as u64, &mut packed);
            varint(u32::from_be_bytes(h[12..].try_into()?) as u64, &mut packed);
        }
        let mut i = 0;
        let mut last = 0u64;
        for h in &hs {
            last += getvar(&packed, &mut i)?;
            let ply = getvar(&packed, &mut i)? as u32;
            let next = getvar(&packed, &mut i)? as u32;
            if [
                last.to_be_bytes().as_slice(),
                &ply.to_be_bytes(),
                &next.to_be_bytes(),
            ]
            .concat()
                != h.as_slice()
            {
                return Err("posting compression loss".into());
            }
        }
        if i != packed.len() {
            return Err("posting trailing bytes".into());
        }
        rec(&mut list, &k, &packed)?;
        occurrences += hs.len() as u64;
    }
    // Representative physical-schema sidecars. Dictionaries are append-only
    // and unused entries survive deletion. Headers retain PBX2 bytes for
    // comparison; this is not yet normalized production header encoding.
    if a.len() == 3 {
        use std::collections::BTreeSet;
        let names = games
            .iter()
            .flat_map(|g| {
                [
                    &g.header.white,
                    &g.header.black,
                    &g.header.event,
                    &g.header.site,
                ]
            })
            .filter_map(|e| e.name.as_ref())
            .cloned()
            .collect::<BTreeSet<_>>();
        let dictionary = names
            .into_iter()
            .enumerate()
            .map(|(i, n)| (n, i as u32 + 1))
            .collect::<BTreeMap<_, _>>();
        let mut ordered = dictionary
            .iter()
            .map(|(n, id)| (*id, n))
            .collect::<Vec<_>>();
        ordered.sort_by_key(|(id, _)| *id);
        let mut w = writer(p, "entities")?;
        for (id, name) in ordered {
            rec(&mut w, &id.to_be_bytes(), name.as_bytes())?;
        }
        w.flush()?;
        let mut keys = BTreeSet::<[u8; 13]>::new();
        for g in &games {
            let mut fields = Vec::new();
            for (i, e) in [
                &g.header.white,
                &g.header.black,
                &g.header.event,
                &g.header.site,
            ]
            .into_iter()
            .enumerate()
            {
                if let Some(name) = &e.name {
                    fields.push((i as u8, dictionary[name]));
                }
            }
            if let Some(v) = g.header.date.year_opt() {
                fields.push((4, u32::from(v)));
            }
            if let Some(v) = g.header.white_elo {
                fields.push((5, u32::from(v)));
            }
            if let Some(v) = g.header.black_elo {
                fields.push((6, u32::from(v)));
            }
            let result = match g.header.result {
                GameResult::WhiteWin => 1,
                GameResult::BlackWin => 2,
                GameResult::Draw => 3,
                GameResult::Unfinished => 4,
                GameResult::Unknown => 5,
            };
            fields.push((7, result));
            for (f, v) in fields {
                let mut k = [0u8; 13];
                k[0] = f;
                k[1..5].copy_from_slice(&v.to_be_bytes());
                k[5..].copy_from_slice(&g.header.id.0.to_be_bytes());
                if !keys.insert(k) {
                    return Err("duplicate metadata key".into());
                }
            }
        }
        let mut m = writer(p, "metadata")?;
        let mut d = writer(p, "delete-metadata")?;
        let first = games[0].header.id.0.to_be_bytes();
        for k in keys {
            rec(&mut m, &k, &[1])?;
            if k[5..] == first {
                rec(&mut d, &k, &[1])?;
            }
        }
        m.flush()?;
        d.flush()?;
        let mut aggregate_keys = vec![Start::Standard];
        for g in &games {
            if aggregate_keys.len() >= 5 {
                break;
            }
            if !aggregate_keys.contains(&g.start) {
                aggregate_keys.push(g.start.clone());
            }
        }
        let mut rows = BTreeMap::new();
        let mut removed = BTreeMap::new();
        for start in aggregate_keys {
            let key = Index::compact_key(&start)?;
            let q = Query {
                filter: Filter::All,
                position: Some(PositionQuery {
                    position: Position::Exact(start),
                    scope: Scope::Mainline,
                    occurrences: Occurrences::All,
                }),
                sort: Sort::Id,
            };
            for (set, map) in [(&games[..], &mut rows), (&games[1..], &mut removed)] {
                let hits = query(set, &q, &c)?;
                let stats = aggregate(&hits).into_iter().collect::<Vec<_>>();
                map.insert(key, bincode::serialize(&stats)?);
            }
        }
        for (name, map) in [("aggregates", rows), ("delete-aggregates", removed)] {
            let mut w = writer(p, name)?;
            for (k, v) in map {
                rec(&mut w, &k, &v)?;
            }
            w.flush()?;
        }
    }
    let mut del_hits = writer(p, "delete-hits")?;
    let mut del_all = writer(p, "delete-all")?;
    let mut removal = Vec::new();
    Index::visit_game_positions(&games[0], Scope::Mainline, &c, |k, h| {
        removal.push((k, hit(&h)));
        Ok(())
    })?;
    removal.sort();
    for (k, h) in removal {
        rec(&mut del_hits, &k, &h)?;
    }
    if test_vars {
        let mut removal = Vec::new();
        Index::visit_game_positions(&games[0], Scope::AllVariations, &c, |k, h| {
            let mut key = k.to_vec();
            key.extend(hit(&h));
            for i in h.variation {
                key.extend(i.to_be_bytes());
            }
            removal.push(key);
            Ok(())
        })?;
        removal.sort();
        for k in removal {
            rec(&mut del_all, &k, &[1])?;
        }
    }
    del_hits.flush()?;
    del_all.flush()?;
    let mut changed = games[0].clone();
    changed.header.white.name = Some("Portable edit — Å Ω".into());
    changed
        .line
        .initial_comments
        .push("Cross-platform annotation update".into());
    let (f, h, m, a) = parts(&changed)?;
    let id = changed.header.id.0.to_be_bytes();
    for (n, v) in [
        ("mono", f),
        ("headers", h),
        ("moves", m),
        ("annotations", a),
    ] {
        let mut w = writer(p, &format!("patch-{n}"))?;
        rec(&mut w, &id, &v)?;
        w.flush()?;
    }
    // Independent single-field edits, preserving every other partition.
    let original = parts(&games[0])?;
    for kind in ["header", "annotation"] {
        let mut edited = games[0].clone();
        if kind == "header" {
            edited.header.white.name = Some("Header-only Å Ω".into());
        } else {
            edited
                .line
                .initial_comments
                .push("Annotation-only update".into());
        }
        let (f, h, m, a) = parts(&edited)?;
        assert_eq!(m, original.2);
        if kind == "header" {
            assert_ne!(h, original.1);
            assert_eq!(a, original.3);
        } else {
            assert_eq!(h, original.1);
            assert_ne!(a, original.3);
        }
        for (n, v) in [
            ("mono", f),
            ("headers", h),
            ("moves", m),
            ("annotations", a),
        ] {
            let mut w = writer(p, &format!("patch-{kind}-{n}"))?;
            rec(&mut w, &id, &v)?;
            w.flush()?;
        }
    }
    for w in [
        &mut mono,
        &mut headers,
        &mut moves,
        &mut annotations,
        &mut flat,
        &mut dup,
        &mut list,
        &mut all,
        &mut probes,
    ] {
        w.flush()?;
    }
    fs::write(
        p.join("oracle.json"),
        serde_json::to_vec_pretty(
            &serde_json::json!({"games":games.len(),"mainline_occurrences":occurrences,"queries":expected,"variation_postings":test_vars,"codec":"PBX2 split verified byte-exact"}),
        )?,
    )?;
    Ok(())
}
