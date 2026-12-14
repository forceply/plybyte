//! B00/B01/B06 physical screen. Offline source, read-only; isolated experimental
//! LMDB files, never advertised as native indexes. Full raw-row parity after reopen.
use heed::{types::Bytes, CompactionOption, Database, Env, EnvFlags, EnvOpenOptions};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::Instant,
};
type Table = Database<Bytes, Bytes>;
const TABLES: [&str; 10] = [
    "meta",
    "headers",
    "moves",
    "annotations",
    "variation-moves",
    "entity-names",
    "position-index",
    "secondary",
    "fragment-summary",
    "record-facts",
];
const MAX_ROWS: usize = 256;
const MAX_BYTES: usize = 2048;
fn open(path: &Path, read_only: bool) -> Env {
    let flags = EnvFlags::NO_SUB_DIR
        | if read_only {
            EnvFlags::READ_ONLY
        } else {
            EnvFlags::empty()
        };
    unsafe {
        EnvOpenOptions::new()
            .map_size(16usize << 30)
            .max_dbs(12)
            .flags(flags)
            .open(path)
    }
    .unwrap()
}
#[derive(Default)]
struct Metric {
    rows: u64,
    keys: u64,
    values: u64,
    max_value: u64,
    value_sizes: BTreeMap<usize, u64>,
}
impl Metric {
    fn add(&mut self, k: &[u8], v: &[u8]) {
        self.rows += 1;
        self.keys += k.len() as u64;
        self.values += v.len() as u64;
        self.max_value = self.max_value.max(v.len() as u64);
        *self.value_sizes.entry(v.len()).or_default() += 1;
    }
    fn report(&self) -> Value {
        json!({"rows":self.rows,"key_bytes":self.keys,"value_bytes":self.values,
        "max_value_bytes":self.max_value,"value_length_histogram":self.value_sizes})
    }
}
fn stats(table: Table, tx: &heed::RoTxn) -> Value {
    let s = table.stat(tx).unwrap();
    json!({"entries":s.entries,"page_size":s.page_size,"branch_pages":s.branch_pages,
        "leaf_pages":s.leaf_pages,"overflow_pages":s.overflow_pages,
        "live_page_bytes":(s.branch_pages+s.leaf_pages+s.overflow_pages) as u64*u64::from(s.page_size)})
}
fn put_var(mut n: u64, out: &mut Vec<u8>) {
    while n >= 128 {
        out.push((n as u8 & 127) | 128);
        n >>= 7;
    }
    out.push(n as u8);
}
fn get_var(data: &[u8], at: &mut usize) -> u64 {
    let mut result = 0;
    for shift in (0..64).step_by(7) {
        let b = data[*at];
        *at += 1;
        assert!(shift != 63 || b <= 1);
        result |= u64::from(b & 127) << shift;
        if b < 128 {
            return result;
        }
    }
    panic!("invalid varint");
}
fn id(k: &[u8]) -> u64 {
    u64::from_be_bytes(k[k.len() - 8..].try_into().unwrap())
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Raw,
    Singleton(usize),
    FullPacked(usize),
    Metadata,
}
impl Mode {
    fn group(self, k: &[u8]) -> Option<&[u8]> {
        match self {
            Self::Singleton(n) | Self::FullPacked(n) if k.first() == Some(&4) => {
                assert_eq!(k.len(), 7);
                Some(&k[..1 + n])
            }
            Self::FullPacked(_) if k.first() == Some(&2) => {
                assert_eq!(k.len(), 49);
                Some(&k[..41])
            }
            Self::Metadata if matches!(k.first(), Some(1..=10 | 20..=23)) => {
                assert!(k.len() >= 9);
                Some(&k[..k.len() - 8])
            }
            _ => None,
        }
    }
    fn entry(self, first: &[u8], prev: &[u8], k: &[u8], v: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        match self {
            Self::FullPacked(_) if k.first() == Some(&2) => {
                let delta = if prev.is_empty() {
                    0
                } else {
                    id(k).checked_sub(id(prev)).unwrap()
                };
                if !prev.is_empty() {
                    assert!(delta > 0);
                    assert_eq!(self.group(first), self.group(k));
                }
                put_var(delta, &mut out);
                put_var(v.len() as u64, &mut out);
                out.extend_from_slice(v);
            }
            Self::Singleton(n) | Self::FullPacked(n) => {
                out.extend_from_slice(&k[1 + n..]);
                put_var(v.len() as u64, &mut out);
                out.extend_from_slice(v);
            }
            Self::Metadata => {
                assert!(v.is_empty());
                if !prev.is_empty() {
                    assert_eq!(self.group(first), self.group(k));
                    let delta = id(k).checked_sub(id(prev)).unwrap();
                    assert!(delta > 0);
                    put_var(delta, &mut out);
                }
            }
            Self::Raw => unreachable!(),
        }
        out
    }
    fn decode(self, k: &[u8], v: &[u8], mut visit: impl FnMut(&[u8], &[u8])) {
        if self.group(k).is_none() {
            visit(k, v);
            return;
        }
        let mut at = 0;
        match self {
            Self::FullPacked(_) if k.first() == Some(&2) => {
                let mut key = k.to_vec();
                let mut bucket = id(k);
                let mut count = 0;
                while at < v.len() {
                    let delta = get_var(v, &mut at);
                    if count == 0 {
                        assert_eq!(delta, 0);
                    } else {
                        assert!(delta > 0);
                    }
                    bucket = bucket.checked_add(delta).unwrap();
                    key[41..].copy_from_slice(&bucket.to_be_bytes());
                    let len = usize::try_from(get_var(v, &mut at)).unwrap();
                    visit(&key, &v[at..at + len]);
                    at += len;
                    count += 1;
                }
                assert!(count > 0 && count <= MAX_ROWS);
            }
            Self::Singleton(n) | Self::FullPacked(n) => {
                let mut key = k[..1 + n].to_vec();
                let base = key.len();
                let mut count = 0;
                while at < v.len() {
                    let suffix = 6 - n;
                    key.truncate(base);
                    key.extend_from_slice(&v[at..at + suffix]);
                    at += suffix;
                    if count == 0 {
                        assert_eq!(key, k);
                    }
                    let len = usize::try_from(get_var(v, &mut at)).unwrap();
                    visit(&key, &v[at..at + len]);
                    at += len;
                    count += 1;
                }
                assert!(count > 0 && count <= MAX_ROWS);
            }
            Self::Metadata => {
                let mut key = k.to_vec();
                let base = k.len() - 8;
                let mut last = id(k);
                let mut count = 1;
                visit(k, &[]);
                while at < v.len() {
                    let delta = get_var(v, &mut at);
                    assert!(delta > 0);
                    last = last.checked_add(delta).unwrap();
                    key[base..].copy_from_slice(&last.to_be_bytes());
                    visit(&key, &[]);
                    count += 1;
                }
                assert!(count <= MAX_ROWS);
            }
            Self::Raw => unreachable!(),
        }
    }
}
// Parse the existing public posting encoding for B00 row-level distribution.
// A block may contain many positions' singleton routes only via the route bucket;
// frequent-position headers store distinct-game counts, not occurrence counts.
fn posting_counts(v: &[u8]) -> (u64, u64) {
    let mut at = 0;
    let mut games = 0;
    let mut occurrences = 0;
    let mut last = 0u64;
    while at < v.len() {
        let d = get_var(v, &mut at);
        let now = last.checked_add(d).unwrap();
        if occurrences == 0 || now != last {
            games += 1;
        }
        last = now;
        let _ply = get_var(v, &mut at);
        let path = get_var(v, &mut at);
        assert!(path <= 256 && path % 2 == 0);
        for _ in 0..path {
            let _ = get_var(v, &mut at);
        }
        let _next = get_var(v, &mut at);
        occurrences += 1;
    }
    (games, occurrences)
}
fn audit(src: &Env) -> Value {
    let tx = src.read_txn().unwrap();
    let mut all = BTreeMap::new();
    for name in TABLES {
        let table = src
            .open_database::<Bytes, Bytes>(&tx, Some(name))
            .unwrap()
            .unwrap();
        let mut metric = Metric::default();
        let mut tags: BTreeMap<u8, Metric> = BTreeMap::new();
        let mut frequency = BTreeMap::<u64, u64>::new();
        let mut posting_rows = BTreeMap::<(u8, u64), (u64, u64)>::new();
        for row in table.iter(&tx).unwrap() {
            let (k, v) = row.unwrap();
            metric.add(k, v);
            if name == "position-index" || name == "secondary" {
                let tag = k[0];
                tags.entry(tag).or_default().add(k, v);
                if name == "position-index" {
                    let payload = match tag {
                        1 => {
                            assert!(v.len() >= 8);
                            let count = u64::from_le_bytes(v[..8].try_into().unwrap());
                            *frequency.entry(count).or_default() += 1;
                            Some(&v[8..])
                        }
                        2 | 4 => Some(v),
                        _ => None,
                    };
                    if let Some(p) = payload {
                        if !p.is_empty() {
                            let (g, o) = posting_counts(p);
                            let e = posting_rows.entry((tag, g)).or_default();
                            e.0 += 1;
                            e.1 += o;
                        }
                    }
                }
            }
        }
        let tag_report: BTreeMap<u8, Value> = tags.iter().map(|(&k, m)| (k, m.report())).collect();
        let rows:Vec<_>=posting_rows.into_iter().map(|((tag,g),(rows,o))|json!({"tag":tag,"distinct_games_in_row":g,"rows":rows,"occurrences":o})).collect();
        all.insert(
            name,
            json!({"physical":stats(table,&tx),"payload":metric.report(),"namespaces":tag_report,
            "repeated_key_game_cardinality":frequency,"posting_row_distribution":rows}),
        );
    }
    json!(all)
}
// Representation-level route/metadata key lookup, not chess-query timing.
fn point_get<'a>(table: Table, tx: &'a heed::RoTxn, mode: Mode, key: &[u8]) -> Option<&'a [u8]> {
    if mode.group(key).is_none() {
        return table.get(tx, key).unwrap();
    }
    let (start, payload) = table.get_lower_than_or_equal_to(tx, key).unwrap()?;
    if mode.group(start) != mode.group(key) {
        return None;
    }
    // Borrow the original payload slice directly, with no result allocation.
    match mode {
        Mode::FullPacked(_) if key.first() == Some(&2) => {
            let mut at = 0;
            let mut bucket = id(start);
            let target = id(key);
            while at < payload.len() {
                bucket = bucket.checked_add(get_var(payload, &mut at)).unwrap();
                let len = usize::try_from(get_var(payload, &mut at)).unwrap();
                let v = &payload[at..at + len];
                at += len;
                match bucket.cmp(&target) {
                    std::cmp::Ordering::Equal => return Some(v),
                    std::cmp::Ordering::Greater => return None,
                    _ => {}
                }
            }
            None
        }
        Mode::Singleton(n) | Mode::FullPacked(n) => {
            let mut at = 0;
            while at < payload.len() {
                let suffix = &payload[at..at + 6 - n];
                at += 6 - n;
                let len = usize::try_from(get_var(payload, &mut at)).unwrap();
                let v = &payload[at..at + len];
                at += len;
                match suffix.cmp(&key[1 + n..]) {
                    std::cmp::Ordering::Equal => return Some(v),
                    std::cmp::Ordering::Greater => return None,
                    _ => {}
                }
            }
            None
        }
        Mode::Metadata => {
            let mut at = 0;
            let mut last = id(start);
            let target = id(key);
            while last < target && at < payload.len() {
                last = last.checked_add(get_var(payload, &mut at)).unwrap();
            }
            (last == target).then_some(&[])
        }
        Mode::Raw => unreachable!(),
    }
}
fn point_screen(
    original: Table,
    tx: &heed::RoTxn,
    table: Table,
    c: &heed::RoTxn,
    mode: Mode,
) -> Value {
    // Identical deterministic sample set for every representation of this table.
    // Include perturbed keys, whose presence/absence is checked against source.
    let stride = (original.len(tx).unwrap() / 2048).max(1);
    let mut queries = Vec::new();
    for (i, row) in original.iter(tx).unwrap().enumerate() {
        if (i as u64) % stride != 0 {
            continue;
        }
        let (k, _) = row.unwrap();
        queries.push(k.to_vec());
        let mut probe = k.to_vec();
        if let Some(last) = probe.last_mut() {
            *last ^= 1;
            queries.push(probe);
        }
    }
    let mut present = 0;
    for key in &queries {
        let expect = original.get(tx, key).unwrap();
        present += u64::from(expect.is_some());
        assert_eq!(point_get(table, c, mode, key), expect);
    }
    let mut samples = Vec::new();
    for _ in 0..30 {
        let t = Instant::now();
        for key in &queries {
            std::hint::black_box(point_get(table, c, mode, std::hint::black_box(key)));
        }
        samples.push(t.elapsed().as_nanos() as u64);
    }
    json!({"queries_per_sample":queries.len(),"present":present,"absent":queries.len() as u64-present,"samples_ns":samples,
           "scope":"raw key lookup, sampled exact byte equality; not semantic position or metadata queries"})
}
fn aligned_scan(src: &Env) -> Value {
    let tx = src.read_txn().unwrap();
    let headers = src
        .open_database::<Bytes, Bytes>(&tx, Some("headers"))
        .unwrap()
        .unwrap();
    let moves = src
        .open_database::<Bytes, Bytes>(&tx, Some("moves"))
        .unwrap()
        .unwrap();
    // Exact match of both columns is established for the projected fixture.
    // This is not a general-purpose cursor join for other record kinds.
    let mut mit = moves.iter(&tx).unwrap();
    let mut count = 0u64;
    for row in headers.iter(&tx).unwrap() {
        let (k, _) = row.unwrap();
        let (mk, mv) = mit.next().expect("missing moves row").unwrap();
        assert_eq!(k, mk);
        assert_eq!(moves.get(&tx, k).unwrap(), Some(mv));
        count += 1;
    }
    assert!(mit.next().is_none());
    let mut runs = Vec::new();
    for r in 0..31 {
        let mut result = Vec::new();
        for mode in if r % 2 == 0 {
            ["point", "cursor"]
        } else {
            ["cursor", "point"]
        } {
            let t = Instant::now();
            let mut sink = 0u64;
            let mut mi = moves.iter(&tx).unwrap();
            for row in headers.iter(&tx).unwrap() {
                let (k, h) = row.unwrap();
                let m = if mode == "point" {
                    moves.get(&tx, k).unwrap().unwrap()
                } else {
                    let (mk, m) = mi.next().unwrap().unwrap();
                    assert_eq!(k, mk);
                    m
                };
                // Same sink for the two arms: deliberately cheap physical access.
                sink = sink
                    .wrapping_add(h.len() as u64)
                    .wrapping_add(m.len() as u64)
                    .wrapping_add(u64::from(*m.first().unwrap_or(&0)))
                    .wrapping_add(u64::from(*m.last().unwrap_or(&0)));
                std::hint::black_box((k, h, m));
            }
            let elapsed = t.elapsed().as_nanos() as u64;
            result.push(json!({"mode":mode,"ns":elapsed,"sink":sink}));
        }
        assert_eq!(result[0]["sink"], result[1]["sink"]);
        if r > 0 {
            runs.push(result);
        }
    }
    json!({"records":count,"paired_samples":runs,"scope":"verified aligned physical header/moves rows, no replay or predicate evaluation"})
}
fn prototype(src: &Env, table_name: &str, mode: Mode, dest: &Path) -> Value {
    let tx = src.read_txn().unwrap();
    let original = src
        .open_database::<Bytes, Bytes>(&tx, Some(table_name))
        .unwrap()
        .unwrap();
    assert!(!dest.exists());
    let env = open(dest, false);
    let t = Instant::now();
    let mut wr = env.write_txn().unwrap();
    let table = env
        .create_database::<Bytes, Bytes>(&mut wr, Some("rows"))
        .unwrap();
    let mut first = Vec::new();
    let mut prev = Vec::new();
    let mut bytes = Vec::new();
    let mut count = 0;
    let flush = |wr: &mut heed::RwTxn,
                 first: &mut Vec<u8>,
                 prev: &mut Vec<u8>,
                 bytes: &mut Vec<u8>,
                 count: &mut usize| {
        if *count != 0 {
            table.put(wr, first, bytes).unwrap();
            first.clear();
            prev.clear();
            bytes.clear();
            *count = 0;
        }
    };
    for item in original.iter(&tx).unwrap() {
        let (k, v) = item.unwrap();
        if mode.group(k).is_none() {
            flush(&mut wr, &mut first, &mut prev, &mut bytes, &mut count);
            table.put(&mut wr, k, v).unwrap();
            // Raw rows are accounted via destination scan after commit.
            continue;
        }
        if count > 0 && (mode.group(&first) != mode.group(k) || count == MAX_ROWS) {
            flush(&mut wr, &mut first, &mut prev, &mut bytes, &mut count);
        }
        let mut entry = mode.entry(&first, &prev, k, v);
        if count > 0 && bytes.len() + entry.len() > MAX_BYTES {
            flush(&mut wr, &mut first, &mut prev, &mut bytes, &mut count);
            entry = mode.entry(&first, &prev, k, v);
        }
        if count == 0 {
            first.extend_from_slice(k);
        }
        bytes.extend(entry);
        prev.clear();
        prev.extend_from_slice(k);
        count += 1;
    }
    flush(&mut wr, &mut first, &mut prev, &mut bytes, &mut count);
    wr.commit().unwrap();
    let build_ns = t.elapsed().as_nanos() as u64;
    let allocated = fs::metadata(dest).unwrap().len();
    let compact = dest.with_extension("compact.pb");
    let t = Instant::now();
    env.copy_to_path(&compact, CompactionOption::Enabled)
        .unwrap();
    let compact_ns = t.elapsed().as_nanos() as u64;
    let compacted = fs::metadata(&compact).unwrap().len();
    drop(env);
    let copy = open(&compact, true);
    let c = copy.read_txn().unwrap();
    let table = copy
        .open_database::<Bytes, Bytes>(&c, Some("rows"))
        .unwrap()
        .unwrap();
    let mut expected = original.iter(&tx).unwrap();
    let mut verified = 0u64;
    let mut stored = Metric::default();
    let t = Instant::now();
    for item in table.iter(&c).unwrap() {
        let (k, v) = item.unwrap();
        stored.add(k, v);
        mode.decode(k, v, |key, value| {
            let (ek, ev) = expected.next().expect("extra decoded row").unwrap();
            assert_eq!(key, ek);
            assert_eq!(value, ev);
            verified += 1;
        });
    }
    assert!(expected.next().is_none(), "missing decoded row");
    assert_eq!(verified, original.len(&tx).unwrap());
    let verification_ns = t.elapsed().as_nanos() as u64;
    let point = point_screen(original, &tx, table, &c, mode);
    json!({"mode":format!("{mode:?}"),"source_table":table_name,"build_ns":build_ns,"allocated_file_bytes":allocated,
        "compacted_file_bytes":compacted,"compact_ns":compact_ns,"physical":stats(table,&c),
        "payload":stored.report(),"verified_raw_rows":verified,"verification_ns":verification_ns,"point_screen":point,
        "scope":"offline byte-exact representation only; not query or mutation qualification"})
}
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert!(args.len() == 3 || args.len() == 4 && args[3] == "--full-packed");
    let src = PathBuf::from(&args[1]);
    let dir = PathBuf::from(&args[2]);
    fs::create_dir_all(&dir).unwrap();
    let env = open(&src, true);
    if args.len() == 4 {
        let mut candidates = Vec::new();
        for (name, mode) in [
            ("position-control", Mode::Raw),
            ("position-prefix16", Mode::Singleton(2)),
            ("position-full-packed", Mode::FullPacked(2)),
        ] {
            candidates.push(prototype(
                &env,
                "position-index",
                mode,
                &dir.join(format!("{name}.pb")),
            ));
        }
        println!(
            "{}",
            json!({"source_file_bytes":fs::metadata(src).unwrap().len(),"candidates":candidates,"scope":"lossless bounded repeated exact key sharing, plus previous singleton packing; no native format promotion"})
        );
        return;
    }
    let tables = audit(&env);
    let scan = aligned_scan(&env);
    eprintln!("physical audit and aligned scan complete");
    let mut candidates = Vec::new();
    for (name, table, mode) in [
        ("position-control", "position-index", Mode::Raw),
        ("position-prefix16", "position-index", Mode::Singleton(2)),
        ("position-prefix24", "position-index", Mode::Singleton(3)),
        ("metadata-control", "secondary", Mode::Raw),
        ("metadata-delta", "secondary", Mode::Metadata),
    ] {
        candidates.push(prototype(
            &env,
            table,
            mode,
            &dir.join(format!("{name}.pb")),
        ));
    }
    println!(
        "{}",
        json!({"source_file_bytes":fs::metadata(src).unwrap().len(),"tables":tables,"aligned_scan":scan,"candidates":candidates})
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn codecs() {
        let routes = [vec![4, 1, 2, 3, 4, 5, 6], vec![4, 1, 2, 3, 4, 5, 7]];
        for mode in [Mode::Singleton(2), Mode::Singleton(3)] {
            let payloads = [vec![0, 1, 2, 3], vec![7; 301]];
            let mut v = mode.entry(&routes[0], &[], &routes[0], &payloads[0]);
            v.extend(mode.entry(&routes[0], &routes[0], &routes[1], &payloads[1]));
            let mut got = Vec::new();
            mode.decode(&routes[0], &v, |k, v| got.push((k.to_vec(), v.to_vec())));
            assert_eq!(
                got,
                vec![
                    (routes[0].clone(), payloads[0].clone()),
                    (routes[1].clone(), payloads[1].clone())
                ]
            );
        }
        let key = |id: u64| {
            let mut k = vec![3, 0, 0];
            k.extend(id.to_be_bytes());
            k
        };
        let ids = [1, 2, 129, u64::MAX];
        let keys: Vec<_> = ids.iter().copied().map(key).collect();
        let mut v = Vec::new();
        for i in 0..keys.len() {
            v.extend(Mode::Metadata.entry(
                &keys[0],
                if i == 0 { &[] } else { &keys[i - 1] },
                &keys[i],
                &[],
            ));
        }
        let mut got = Vec::new();
        Mode::Metadata.decode(&keys[0], &v, |k, v| {
            assert!(v.is_empty());
            got.push(k.to_vec());
        });
        assert_eq!(got, keys);
        let make = |bucket: u64| {
            let mut k = vec![2; 41];
            k.extend(bucket.to_be_bytes());
            k
        };
        let ks = [make(0), make(1), make(129), make(u64::MAX)];
        let vs = [vec![1, 2, 3], vec![4; 120], vec![6, 7], vec![8, 9]];
        let mode = Mode::FullPacked(2);
        let mut v = Vec::new();
        for i in 0..ks.len() {
            v.extend(mode.entry(
                &ks[0],
                if i == 0 { &[] } else { &ks[i - 1] },
                &ks[i],
                &vs[i],
            ));
        }
        let mut got = Vec::new();
        mode.decode(&ks[0], &v, |k, v| got.push((k.to_vec(), v.to_vec())));
        assert_eq!(got, ks.into_iter().zip(vs).collect::<Vec<_>>());
        let counter_key = vec![24, b'A', 0, 0];
        let counter = 17u64.to_le_bytes();
        assert!(Mode::Metadata.group(&counter_key).is_none());
        Mode::Metadata.decode(&counter_key, &counter, |k, v| {
            assert_eq!(k, &counter_key);
            assert_eq!(v, &counter);
        });
    }
}
