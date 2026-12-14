//! B02/B03: offline exact membership representations on existing mutable
//! native position postings. The source occurrence data is not modified.
//! This is a game-membership screen, not an occurrence/witness or mutation format.
use heed::{types::Bytes, CompactionOption, Database, Env, EnvFlags, EnvOpenOptions, RoTxn};
use roaring::RoaringTreemap;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    time::Instant,
};

type Table = Database<Bytes, Bytes>;
type Key = [u8; 40];
const CHUNK: usize = 256;
const MAX_SPAN: u64 = 65536;
fn env(path: &Path, read_only: bool) -> Env {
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
fn put(mut v: u64, out: &mut Vec<u8>) {
    while v >= 128 {
        out.push((v as u8 & 127) | 128);
        v >>= 7;
    }
    out.push(v as u8)
}
fn get(data: &[u8], at: &mut usize) -> Option<u64> {
    let mut v = 0;
    for shift in (0..64).step_by(7) {
        let b = *data.get(*at)?;
        *at += 1;
        if shift == 63 && b > 1 {
            return None;
        }
        v |= u64::from(b & 127) << shift;
        if b < 128 {
            return Some(v);
        }
    }
    None
}
fn membership(payload: &[u8]) -> Vec<u64> {
    let mut at = 0;
    let mut id = 0u64;
    let mut out = Vec::new();
    while at < payload.len() {
        id = id.checked_add(get(payload, &mut at).unwrap()).unwrap();
        assert!(id > 0);
        if out.last() != Some(&id) {
            out.push(id);
        }
        let _ply = get(payload, &mut at).unwrap();
        let n = get(payload, &mut at).unwrap();
        assert!(n <= 256 && n % 2 == 0);
        for _ in 0..n {
            get(payload, &mut at).unwrap();
        }
        get(payload, &mut at).unwrap();
    }
    assert!(out.windows(2).all(|w| w[0] < w[1]));
    out
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
enum Codec {
    Delta = 0,
    Bitpack = 1,
    EliasFano = 2,
    Bitmap = 3,
    Runs = 4,
    Complement = 5,
    Roaring = 6,
}
const CODECS: [Codec; 7] = [
    Codec::Delta,
    Codec::Bitpack,
    Codec::EliasFano,
    Codec::Bitmap,
    Codec::Runs,
    Codec::Complement,
    Codec::Roaring,
];
fn width(v: u64) -> usize {
    (64 - v.leading_zeros()) as usize
}
fn set_bits(v: &mut [u8], at: usize, n: usize, value: u64) {
    for i in 0..n {
        if (value >> i) & 1 == 1 {
            v[(at + i) / 8] |= 1 << ((at + i) % 8);
        }
    }
}
fn bits(v: &[u8], at: usize, n: usize) -> u64 {
    let mut result = 0;
    for i in 0..n {
        result |= u64::from((v[(at + i) / 8] >> ((at + i) % 8)) & 1) << i;
    }
    result
}
fn encode(ids: &[u64], codec: Codec) -> Option<Vec<u8>> {
    assert!(!ids.is_empty() && ids.len() <= CHUNK && ids.windows(2).all(|w| w[0] < w[1]));
    let first = ids[0];
    let span = ids.last()?.checked_sub(first)?;
    let n = ids.len();
    let mut v = vec![codec as u8];
    put(n as u64, &mut v);
    put(first, &mut v);
    put(span, &mut v);
    match codec {
        Codec::Delta => {
            for w in ids.windows(2) {
                put(w[1] - w[0], &mut v);
            }
        }
        Codec::Bitpack => {
            let w = width(span);
            let mut body = vec![0; (n * w).div_ceil(8)];
            for (i, &id) in ids.iter().enumerate() {
                set_bits(&mut body, i * w, w, id - first);
            }
            v.extend(body);
        }
        Codec::EliasFano => {
            let l = width(span / (n as u64)).saturating_sub(1);
            let hi_len = (span >> l).checked_add(n as u64)?;
            if hi_len > MAX_SPAN {
                return None;
            }
            let mut low = vec![0; (n * l).div_ceil(8)];
            let mut high = vec![0; (hi_len as usize).div_ceil(8)];
            let mask = if l == 0 { 0 } else { (1u64 << l) - 1 };
            for (i, &id) in ids.iter().enumerate() {
                let x = id - first;
                set_bits(&mut low, i * l, l, x & mask);
                let p = (x >> l) as usize + i;
                high[p / 8] |= 1 << (p % 8);
            }
            v.extend(low);
            v.extend(high);
        }
        Codec::Bitmap => {
            if span >= MAX_SPAN {
                return None;
            }
            let mut body = vec![0; (span as usize + 1).div_ceil(8)];
            for &id in ids {
                let x = (id - first) as usize;
                body[x / 8] |= 1 << (x % 8);
            }
            v.extend(body);
        }
        Codec::Runs => {
            let mut at = 0;
            let mut previous = first;
            while at < n {
                let start = ids[at];
                let mut end = at + 1;
                while end < n && ids[end] - ids[end - 1] == 1 {
                    end += 1;
                }
                put(start - previous, &mut v);
                put((end - at) as u64, &mut v);
                previous = ids[end - 1];
                at = end;
            }
        }
        Codec::Complement => {
            if span >= MAX_SPAN || span + 1 > 2 * n as u64 {
                return None;
            }
            let mut prev = first;
            let mut holes = 0;
            for w in ids.windows(2) {
                for x in w[0] + 1..w[1] {
                    put(x - prev, &mut v);
                    prev = x;
                    holes += 1;
                }
            }
            assert_eq!(holes, span + 1 - n as u64);
        }
        Codec::Roaring => {
            let bitmap: RoaringTreemap = ids.iter().map(|id| id - first).collect();
            bitmap.serialize_into(&mut v).ok()?;
        }
    }
    Some(v)
}
fn decode(v: &[u8]) -> Option<Vec<u64>> {
    let codec = *v.first()?;
    let mut at = 1;
    let n = usize::try_from(get(v, &mut at)?).ok()?;
    if n == 0 || n > CHUNK {
        return None;
    }
    let first = get(v, &mut at)?;
    let span = get(v, &mut at)?;
    let end = first.checked_add(span)?;
    let mut out = Vec::with_capacity(n);
    match codec {
        0 => {
            let mut last = first;
            out.push(last);
            for _ in 1..n {
                let d = get(v, &mut at)?;
                if d == 0 {
                    return None;
                }
                last = last.checked_add(d)?;
                out.push(last);
            }
        }
        1 => {
            let w = width(span);
            let len = (n * w).div_ceil(8);
            let body = v.get(at..at + len)?;
            at += len;
            for i in 0..n {
                out.push(first.checked_add(bits(body, i * w, w))?);
            }
        }
        2 => {
            let l = width(span / (n as u64)).saturating_sub(1);
            let hi_len = (span >> l).checked_add(n as u64)?;
            if hi_len > MAX_SPAN {
                return None;
            }
            let lo_len = (n * l).div_ceil(8);
            let high_bytes = (hi_len as usize).div_ceil(8);
            let low = v.get(at..at + lo_len)?;
            at += lo_len;
            let high = v.get(at..at + high_bytes)?;
            at += high_bytes;
            for p in 0..hi_len as usize {
                if high[p / 8] & (1 << (p % 8)) != 0 {
                    let i = out.len();
                    if i >= n || p < i {
                        return None;
                    }
                    let x =
                        ((p - i) as u64)
                            .checked_shl(l as u32)?
                            .checked_add(bits(low, i * l, l))?;
                    out.push(first.checked_add(x)?);
                }
            }
        }
        3 => {
            if span >= MAX_SPAN {
                return None;
            }
            let len = (span as usize + 1).div_ceil(8);
            let body = v.get(at..at + len)?;
            at += len;
            for x in 0..=span as usize {
                if body[x / 8] & (1 << (x % 8)) != 0 {
                    out.push(first.checked_add(x as u64)?);
                }
            }
        }
        4 => {
            let mut previous = first;
            while out.len() < n {
                let gap = get(v, &mut at)?;
                let count = usize::try_from(get(v, &mut at)?).ok()?;
                if count == 0 || count > n - out.len() {
                    return None;
                }
                let start = previous.checked_add(gap)?;
                for i in 0..count {
                    out.push(start.checked_add(i as u64)?);
                }
                previous = *out.last()?;
            }
        }
        5 => {
            if span >= MAX_SPAN || span + 1 > 2 * n as u64 || span + 1 < n as u64 {
                return None;
            }
            let holes = span + 1 - n as u64;
            let mut missing = BTreeSet::new();
            let mut prev = first;
            for _ in 0..holes {
                let d = get(v, &mut at)?;
                if d == 0 {
                    return None;
                }
                prev = prev.checked_add(d)?;
                if prev >= end {
                    return None;
                }
                missing.insert(prev);
            }
            for x in first..=end {
                if !missing.contains(&x) {
                    out.push(x);
                }
            }
        }
        6 => {
            let mut cursor = Cursor::new(v.get(at..)?);
            let bitmap = RoaringTreemap::deserialize_from(&mut cursor).ok()?;
            if bitmap.len() != n as u64 {
                return None;
            }
            at += usize::try_from(cursor.position()).ok()?;
            for x in bitmap {
                out.push(first.checked_add(x)?);
            }
        }
        _ => return None,
    }
    if at != v.len()
        || out.len() != n
        || out.first() != Some(&first)
        || out.last() != Some(&end)
        || !out.windows(2).all(|w| w[0] < w[1])
    {
        return None;
    }
    Some(out)
}
fn adaptive(ids: &[u64]) -> Vec<u8> {
    CODECS
        .iter()
        .filter_map(|&c| encode(ids, c))
        .min_by_key(Vec::len)
        .unwrap()
}
// Read complete source membership from the actual repeated-position header
// and ordered 128-ID-range block rows; verify count against header.
fn source_members(table: Table, tx: &RoTxn, k: &Key, header: &[u8]) -> Vec<u64> {
    let count = u64::from_le_bytes(header[..8].try_into().unwrap());
    if header.len() > 8 {
        let ids = membership(&header[8..]);
        assert_eq!(ids.len() as u64, count);
        return ids;
    }
    let mut prefix = vec![2];
    prefix.extend(k);
    let mut end = prefix.clone();
    while let Some(x) = end.pop() {
        if x < 255 {
            end.push(x + 1);
            break;
        }
    }
    use std::ops::Bound;
    let mut ids = Vec::new();
    for row in table
        .range(
            tx,
            &(
                Bound::Included(prefix.as_slice()),
                Bound::Excluded(end.as_slice()),
            ),
        )
        .unwrap()
    {
        let (b, v) = row.unwrap();
        assert_eq!(b.len(), 49);
        let block = u64::from_be_bytes(b[41..].try_into().unwrap());
        let m = membership(v);
        assert!(m.iter().all(|id| id / 128 == block));
        ids.extend(m);
    }
    assert!(ids.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(ids.len() as u64, count);
    ids
}
fn row_key(k: &Key, block: usize) -> Vec<u8> {
    let mut v = k.to_vec();
    v.extend((block as u64).to_be_bytes());
    v
}
struct Writer {
    env: Env,
    path: PathBuf,
}
impl Writer {
    fn new(path: PathBuf) -> Self {
        assert!(!path.exists());
        Self {
            env: env(&path, false),
            path,
        }
    }
}
fn lookup(table: Table, tx: &RoTxn, k: &Key) -> Vec<u64> {
    let mut out = Vec::new();
    for i in 0.. {
        let Some(v) = table.get(tx, &row_key(k, i)).unwrap() else {
            break;
        };
        out.extend(decode(v).expect("valid membership block"));
    }
    assert!(out.windows(2).all(|w| w[0] < w[1]));
    out
}
fn main() {
    let a: Vec<_> = std::env::args_os().collect();
    assert_eq!(a.len(), 3);
    let src = PathBuf::from(&a[1]);
    let dir = PathBuf::from(&a[2]);
    fs::create_dir_all(&dir).unwrap();
    let e = env(&src, true);
    let tx = e.read_txn().unwrap();
    let source = e
        .open_database::<Bytes, Bytes>(&tx, Some("position-index"))
        .unwrap()
        .unwrap();
    let mut ranks = Vec::new();
    for row in source.iter(&tx).unwrap() {
        let (k, v) = row.unwrap();
        if k[0] != 1 {
            break;
        }
        assert_eq!(k.len(), 41);
        let key: Key = k[1..].try_into().unwrap();
        ranks.push((u64::from_le_bytes(v[..8].try_into().unwrap()), key));
    }
    ranks.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let hot: BTreeMap<Key, usize> = ranks
        .iter()
        .take(2048)
        .enumerate()
        .map(|(i, (_, k))| (*k, i))
        .collect();
    let configs = [
        ("all-delta", usize::MAX, false),
        ("all-adaptive", usize::MAX, true),
        ("hot128", 128, true),
        ("hot512", 512, true),
        ("hot2048", 2048, true),
    ];
    let writers: Vec<_> = configs
        .iter()
        .map(|(n, _, _)| Writer::new(dir.join(format!("{n}.pb"))))
        .collect();
    let mut wr: Vec<_> = writers.iter().map(|w| w.env.write_txn().unwrap()).collect();
    let tables: Vec<_> = writers
        .iter()
        .zip(&mut wr)
        .map(|(w, t)| {
            w.env
                .create_database::<Bytes, Bytes>(t, Some("members"))
                .unwrap()
        })
        .collect();
    let mut payload = [0u64; 7];
    let mut eligible = [0u64; 7];
    let mut choices = [0u64; 7];
    let mut selected_bytes = [0u64; 5];
    let mut rows = [0u64; 5];
    let mut membership_total = 0u64;
    let mut blocks = 0u64;
    let start = Instant::now();
    for row in source.iter(&tx).unwrap() {
        let (k, v) = row.unwrap();
        if k[0] != 1 {
            break;
        }
        let key: Key = k[1..].try_into().unwrap();
        let ids = source_members(source, &tx, &key, v);
        membership_total += ids.len() as u64;
        for (i, chunk) in ids.chunks(CHUNK).enumerate() {
            blocks += 1;
            for c in CODECS {
                if let Some(bytes) = encode(chunk, c) {
                    assert_eq!(decode(&bytes).as_deref(), Some(chunk));
                    payload[c as usize] += bytes.len() as u64;
                    eligible[c as usize] += 1;
                }
            }
            let delta = encode(chunk, Codec::Delta).unwrap();
            let best = adaptive(chunk);
            choices[best[0] as usize] += 1;
            for (j, (_, limit, adapt)) in configs.iter().enumerate() {
                if *limit != usize::MAX && !hot.get(&key).is_some_and(|rank| *rank < *limit) {
                    continue;
                }
                let b = if *adapt { &best } else { &delta };
                tables[j].put(&mut wr[j], &row_key(&key, i), b).unwrap();
                rows[j] += 1;
                selected_bytes[j] += b.len() as u64;
            }
        }
    }
    for t in wr {
        t.commit().unwrap();
    }
    let build_ns = start.elapsed().as_nanos() as u64;
    let mut reports = Vec::new();
    for (j, w) in writers.into_iter().enumerate() {
        let (name, limit, _) = configs[j];
        let allocated = fs::metadata(&w.path).unwrap().len();
        let copy = w.path.with_extension("compact.pb");
        assert!(!copy.exists());
        w.env
            .copy_to_path(&copy, CompactionOption::Enabled)
            .unwrap();
        drop(w);
        let compacted = fs::metadata(&copy).unwrap().len();
        let env = env(&copy, true);
        let r = env.read_txn().unwrap();
        let tab = env
            .open_database::<Bytes, Bytes>(&r, Some("members"))
            .unwrap()
            .unwrap();
        assert_eq!(tab.len(&r).unwrap(), rows[j]);
        let start = Instant::now();
        let mut verified = 0;
        let mut verified_members = 0u64;
        for row in source.iter(&tx).unwrap() {
            let (k, v) = row.unwrap();
            if k[0] != 1 {
                break;
            }
            let key: Key = k[1..].try_into().unwrap();
            let included = limit == usize::MAX || hot.get(&key).is_some_and(|rank| *rank < limit);
            let got = lookup(tab, &r, &key);
            if included {
                let expected = source_members(source, &tx, &key, v);
                assert_eq!(got, expected);
                verified += 1;
                verified_members += got.len() as u64;
            } else {
                assert!(got.is_empty());
            }
        }
        let verify_ns = start.elapsed().as_nanos() as u64;
        let mut queries = Vec::new();
        for rank in [
            0,
            1,
            15,
            63,
            127,
            511,
            2047,
            ranks.len() / 2,
            ranks.len().saturating_sub(1),
        ] {
            if rank >= ranks.len() || rank >= limit {
                continue;
            }
            let (count, k) = ranks[rank];
            let expected = lookup(tab, &r, &k);
            assert_eq!(expected.len() as u64, count);
            let mut samples = Vec::new();
            for i in 0..31 {
                let t = Instant::now();
                let got = std::hint::black_box(lookup(tab, &r, &k));
                let ns = t.elapsed().as_nanos() as u64;
                assert_eq!(got, expected);
                if i > 0 {
                    samples.push(ns);
                }
            }
            queries.push(json!({"rank":rank,"members":count,"samples_ns":samples}));
        }
        reports.push(json!({"name":name,"compacted_file_bytes":compacted,"allocated_file_bytes":allocated,"rows":rows[j],
            "payload_bytes":selected_bytes[j],"verified_positions":verified,"verified_memberships":verified_members,
            "verify_ns":verify_ns,"queries":queries}));
    }
    let codecs:Vec<_>=CODECS.iter().map(|&c|json!({"codec":format!("{c:?}"),"eligible_blocks":eligible[c as usize],"payload_bytes_for_eligible":payload[c as usize],"adaptive_chosen":choices[c as usize]})).collect();
    println!(
        "{}",
        json!({"source_file_bytes":fs::metadata(src).unwrap().len(),"repeated_positions":ranks.len(),"memberships":membership_total,
        "blocks":blocks,"shared_build_ns":build_ns,"codecs":codecs,"representations":reports,
        "scope":"complete repeated-position all-branch game memberships; singleton routing, occurrences, counts/metadata and continuation statistics are separate; hot omission requires exact fallback; no production admission"})
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn codec_roundtrips() {
        for ids in [
            vec![1],
            vec![1, 2, 3, 4, 5],
            vec![1, 3, 8, 20, 124],
            vec![7, 10, 1 << 40, u64::MAX],
            (500..756).filter(|n| n % 11 != 0).collect(),
        ] {
            for c in CODECS {
                if let Some(bytes) = encode(&ids, c) {
                    assert_eq!(decode(&bytes), Some(ids.clone()));
                    let mut extra = bytes.clone();
                    extra.push(0);
                    assert!(decode(&extra).is_none());
                }
            }
            assert_eq!(decode(&adaptive(&ids)), Some(ids));
        }
    }
}
