//! Bounded binary numeric projection and hot query sidecars.
use super::*;
use roaring::RoaringTreemap as Bitmap;
pub(super) const META: &[u8] = b"\x00p3-numeric";
const MAX_META: usize = 128 * 1024 * 1024;
const RECORD: usize = 16;
pub(super) fn append_projection(out: &mut Vec<u8>, h: &Header) -> Result<()> {
    if out.len() > MAX_META - RECORD {
        return Err(Error::Invalid("numeric projection limit".into()));
    }
    // The old research sidecar has two fixed u16 rating slots.
    // Fail explicitly rather than silently truncate a canonical rating.
    let narrow = |fact| {
        known_rating(fact)
            .map(u16::try_from)
            .transpose()
            .map_err(|_| Error::Unsupported("wide rating in legacy numeric sidecar"))
    };
    let values = [
        h.date.year_opt(),
        narrow(h.white_elo)?,
        narrow(h.black_elo)?,
    ];
    out.extend(h.id.0.to_le_bytes());
    let mask = values
        .iter()
        .enumerate()
        .fold(0u8, |m, (i, v)| m | if v.is_some() { 1 << i } else { 0 });
    out.push(mask);
    out.push(metadata::result_idx(h.result) as u8);
    for v in values {
        out.extend(v.unwrap_or(0).to_le_bytes());
    }
    Ok(())
}
pub(super) fn read_projection(bytes: &[u8], cancel: &Cancel) -> Result<metadata::Metadata> {
    if bytes.len() > MAX_META || !bytes.len().is_multiple_of(RECORD) {
        return Err(err("numeric projection length"));
    }
    let mut meta = metadata::Metadata::default();
    let mut ids = BTreeSet::new();
    for r in bytes.chunks_exact(RECORD) {
        cancel.check()?;
        let id = GameId(u64_at(r, 0)?);
        if !ids.insert(id) {
            return Err(err("duplicate numeric ID"));
        }
        if r[8] > 7 {
            return Err(err("numeric flags"));
        }
        let result = match r[9] {
            0 => Fact::Value(Score::WhiteWin),
            1 => Fact::Value(Score::BlackWin),
            2 => Fact::Value(Score::Draw),
            3 => Fact::Value(Score::Unfinished),
            4 => Fact::Missing,
            _ => return Err(err("numeric result")),
        };
        let mut values = [None; 3];
        for (i, v) in values.iter_mut().enumerate() {
            let n = u16::from_le_bytes(r[10 + i * 2..12 + i * 2].try_into().unwrap());
            if r[8] & (1 << i) != 0 {
                *v = Some(n);
            } else if n != 0 {
                return Err(err("unknown numeric field payload"));
            }
        }
        meta.insert_values(
            id,
            values[0],
            [values[1].map(u32::from), values[2].map(u32::from)],
            result,
        );
    }
    Ok(meta)
}
#[derive(Default)]
pub(super) struct HotAccumulator {
    main: Bitmap,
    all: Bitmap,
    stats: [Stats; 4],
}
impl HotAccumulator {
    pub fn observe(&mut self, h: &Hit, m: metadata::Numeric) {
        accumulate_numeric(&mut self.stats[3], h.next, m.result, m.ratings);
        if self.all.insert(h.game.0) {
            accumulate_numeric(&mut self.stats[2], h.next, m.result, m.ratings);
        }
        if h.variation.is_empty() {
            accumulate_numeric(&mut self.stats[1], h.next, m.result, m.ratings);
            if self.main.insert(h.game.0) {
                accumulate_numeric(&mut self.stats[0], h.next, m.result, m.ratings);
            }
        }
    }
    pub fn counts(&self) -> [u64; 2] {
        [self.main.len(), self.all.len()]
    }
    pub fn encode(self) -> Result<(Vec<u8>, Vec<u8>)> {
        let Self { main, all, stats } = self;
        let mut bitmap = Vec::new();
        for b in [main, all] {
            let len = u32::try_from(b.serialized_size())
                .map_err(|_| Error::Invalid("bitmap length".into()))?;
            bitmap.extend(len.to_le_bytes());
            b.serialize_into(&mut bitmap)
                .map_err(|e| Error::Io(e.to_string()))?;
        }
        let mut out = Vec::new();
        for s in stats {
            out.extend((s.len() as u32).to_le_bytes());
            for (m, v) in s {
                out.extend(m.map_or(0, |m| u32::from(m) + 1).to_le_bytes());
                for n in [
                    v.count,
                    v.white_wins,
                    v.black_wins,
                    v.draws,
                    v.unfinished,
                    v.unknown,
                    v.rating_sum,
                    v.rating_count,
                ] {
                    out.extend(n.to_le_bytes());
                }
            }
        }
        if bitmap.len() > MAX_BLOCK || out.len() > MAX_BLOCK {
            return Err(Error::Invalid("hot sidecar size limit".into()));
        }
        Ok((bitmap, out))
    }
}
pub(super) fn hot(
    hits: &[Hit],
    meta: &metadata::Metadata,
    cancel: &Cancel,
) -> Result<(Vec<u8>, Vec<u8>)> {
    let mut accumulator = HotAccumulator::default();
    for h in hits {
        cancel.check()?;
        accumulator.observe(h, meta.get(h.game)?);
    }
    accumulator.encode()
}
fn read_u32(bytes: &[u8], at: &mut usize) -> Result<u32> {
    let v = u32::from_le_bytes(
        bytes
            .get(*at..*at + 4)
            .ok_or_else(|| err("short sidecar"))?
            .try_into()
            .unwrap(),
    );
    *at += 4;
    Ok(v)
}
pub(super) fn read_bitmap(bytes: &[u8], scope: Scope) -> Result<Bitmap> {
    if bytes.len() > MAX_BLOCK {
        return Err(err("bitmap size"));
    }
    let mut at = 0;
    let mut result = None;
    for i in 0..2 {
        let len = read_u32(bytes, &mut at)? as usize;
        let mut part = bytes.get(at..at + len).ok_or_else(|| err("short bitmap"))?;
        if i == usize::from(scope == Scope::AllVariations) {
            let b = Bitmap::deserialize_from(&mut part).map_err(|e| err(&e.to_string()))?;
            if !part.is_empty() {
                return Err(err("trailing bitmap bytes"));
            }
            result = Some(b);
        }
        at += len;
    }
    if at != bytes.len() {
        return Err(err("trailing hot bitmap bytes"));
    }
    Ok(result.unwrap())
}
pub(super) fn read_stats(bytes: &[u8], which: usize, cancel: &Cancel) -> Result<Stats> {
    if bytes.len() > MAX_BLOCK {
        return Err(err("cache size"));
    }
    let mut at = 0;
    let mut stats = Stats::new();
    for i in 0..4 {
        let count = read_u32(bytes, &mut at)? as usize;
        if count > 65537 || count > (bytes.len() - at) / 68 {
            return Err(err("cache bucket count"));
        }
        for _ in 0..count {
            cancel.check()?;
            let m = read_u32(bytes, &mut at)?;
            let next = if m == 0 {
                None
            } else {
                Some(u16::try_from(m - 1).map_err(|_| err("cache move"))?)
            };
            let mut n = [0u64; 8];
            for v in &mut n {
                *v = u64_at(bytes, at)?;
                at += 8;
            }
            let sum = n[1..6].iter().try_fold(0u64, |s, v| s.checked_add(*v));
            if sum != Some(n[0]) || n[7] > n[0].saturating_mul(2) {
                return Err(err("cache stats"));
            }
            if i == which
                && stats
                    .insert(
                        next,
                        OpeningStats {
                            count: n[0],
                            white_wins: n[1],
                            black_wins: n[2],
                            draws: n[3],
                            unfinished: n[4],
                            unknown: n[5],
                            rating_sum: n[6],
                            rating_count: n[7],
                        },
                    )
                    .is_some()
            {
                return Err(err("duplicate cache move"));
            }
        }
    }
    if at != bytes.len() {
        return Err(err("trailing cache bytes"));
    }
    Ok(stats)
}

#[cfg(test)]
mod rating_tests {
    use super::*;

    #[test]
    fn legacy_projection_rejects_wide_ratings_without_partial_write() {
        let mut g = plybyte_conformance::sample_game();
        g.header.white_elo = Fact::Value(u32::from(u16::MAX));
        g.header.black_elo = Fact::Undecodable;
        let mut bytes = Vec::new();
        append_projection(&mut bytes, &g.header).unwrap();
        let meta = read_projection(&bytes, &Cancel::default()).unwrap();
        assert_eq!(meta.get(g.header.id).unwrap().ratings, [Some(65535), None]);
        let before = bytes.clone();
        g.header.white_elo = Fact::Value(65536);
        assert!(append_projection(&mut bytes, &g.header).is_err());
        assert_eq!(bytes, before);
    }
}
