//! Experimental compact encodings and early-window summary ablation.
//! Versioned separately from the existing 217-byte persistent representation.
use super::*;

pub const EARLY_LABELS: u32 = 10;
fn read_planes(b: &[u8]) -> Result<[u64; 12]> {
    if b.len() != 96 {
        return Err(Error::Corrupt("ever plane size".into()));
    }
    let mut out = [0; 12];
    for (v, bytes) in out.iter_mut().zip(b.chunks_exact(8)) {
        *v = u64::from_le_bytes(bytes.try_into().unwrap());
    }
    Ok(out)
}
fn write_planes(p: [u64; 12]) -> [u8; 96] {
    let mut out = [0; 96];
    for (i, v) in p.into_iter().enumerate() {
        out[i * 8..i * 8 + 8].copy_from_slice(&v.to_le_bytes());
    }
    out
}
fn bit_count(ever: &[u64; 12]) -> usize {
    ever.iter().map(|v| v.count_ones() as usize).sum()
}
fn pack_lower(ever: [u64; 12], lower: [u64; 12]) -> Vec<u8> {
    let mut out = vec![0; bit_count(&ever).div_ceil(8)];
    let mut at = 0;
    for (mut e, l) in ever.into_iter().zip(lower) {
        while e != 0 {
            let bit = e & e.wrapping_neg();
            e ^= bit;
            if l & bit != 0 {
                out[at / 8] |= 1 << (at % 8);
            }
            at += 1;
        }
    }
    out
}
fn unpack_lower(ever: [u64; 12], bits: &[u8]) -> Result<[u64; 12]> {
    let n = bit_count(&ever);
    if bits.len() != n.div_ceil(8)
        || !n.is_multiple_of(8) && bits.last().is_some_and(|b| b >> (n % 8) != 0)
    {
        return Err(Error::Corrupt("compact lower plane size or padding".into()));
    }
    let mut out = [0; 12];
    let mut at = 0;
    for (v, mut e) in out.iter_mut().zip(ever) {
        while e != 0 {
            let bit = e & e.wrapping_neg();
            e ^= bit;
            if bits[at / 8] & (1 << (at % 8)) != 0 {
                *v |= bit;
            }
            at += 1;
        }
    }
    Ok(out)
}
/// Lossless alternate encoding. Fixed ever masks, packed lower subset, then
/// unchanged 24 material bounds and turn flags. No dependency on BMI2.
impl FragmentSummary {
    pub const COMPACT_VERSION: u32 = 1;
    pub fn encode_compact(&self) -> Vec<u8> {
        let full = self.encode();
        let ever = read_planes(&full[..96]).expect("fixed planes");
        let lower = read_planes(&full[96..192]).expect("fixed planes");
        let mut out = full[..96].to_vec();
        out.extend(pack_lower(ever, lower));
        out.extend(&full[192..]);
        out
    }
    pub fn decode_compact(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < 121 || bytes.len() > 217 {
            return Err(Error::Corrupt("compact summary size".into()));
        }
        let ever = read_planes(&bytes[..96])?;
        let lower_len = bit_count(&ever).div_ceil(8);
        if bytes.len() != 121 + lower_len {
            return Err(Error::Corrupt("compact summary length".into()));
        }
        let lower = unpack_lower(ever, &bytes[96..96 + lower_len])?;
        let mut full = [0; 217];
        full[..96].copy_from_slice(&bytes[..96]);
        full[96..192].copy_from_slice(&write_planes(lower));
        full[192..].copy_from_slice(&bytes[96 + lower_len..]);
        Self::decode(&full)
    }
    /// Fragment-only scan of a previously fully validated compact record.
    /// The caller must pin the same sealed snapshot and validate every record
    /// with decode_compact before using this path. Material fields are not
    /// needed for a fragment, and lower masks are needed only for Exclude.
    pub fn may_match_compact_verified(bytes: &[u8], q: &CompiledFragment) -> Result<bool> {
        if !(121..=217).contains(&bytes.len()) {
            return Err(Error::Corrupt("compact summary size".into()));
        }
        let ever = read_planes(&bytes[..96])?;
        let n = bit_count(&ever);
        let end = 96 + n.div_ceil(8);
        if bytes.len() != end + 25 || !n.is_multiple_of(8) && bytes[end - 1] >> (n % 8) != 0 {
            return Err(Error::Corrupt("compact summary shape".into()));
        }
        if !q.possible(ever, [0; 12]) {
            return Ok(false);
        }
        if q.query.exclude.0.is_empty() {
            return Ok(true);
        }
        let lower = unpack_lower(ever, &bytes[96..end])?;
        Ok(q.possible(ever, lower))
    }
    /// Alternative lossless sparse-lane encoding, useful for cheap decode.
    /// The 12-bit presence map precedes the nonzero 64-bit lower masks.
    pub const SPARSE_VERSION: u32 = 1;
    pub fn encode_sparse(&self) -> Vec<u8> {
        let full = self.encode();
        let lower = read_planes(&full[96..192]).expect("fixed planes");
        let flags = lower
            .iter()
            .enumerate()
            .fold(0u16, |a, (i, v)| a | ((u16::from(*v != 0)) << i));
        let mut out = full[..96].to_vec();
        out.extend_from_slice(&flags.to_le_bytes());
        for v in lower {
            if v != 0 {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        out.extend_from_slice(&full[192..]);
        out
    }
    fn sparse_planes(bytes: &[u8]) -> Result<([u64; 12], [u64; 12])> {
        if !(123..=219).contains(&bytes.len()) {
            return Err(Error::Corrupt("sparse summary size".into()));
        }
        let ever = read_planes(&bytes[..96])?;
        let flags = u16::from_le_bytes(bytes[96..98].try_into().unwrap());
        if flags >> 12 != 0 || bytes.len() != 123 + 8 * flags.count_ones() as usize {
            return Err(Error::Corrupt("sparse summary flags".into()));
        }
        let mut lower = [0; 12];
        let mut at = 98;
        for (i, v) in lower.iter_mut().enumerate() {
            if flags & (1 << i) != 0 {
                *v = u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
                at += 8;
                if *v == 0 || *v & !ever[i] != 0 {
                    return Err(Error::Corrupt("sparse summary subset".into()));
                }
            }
        }
        Ok((ever, lower))
    }
    pub fn decode_sparse(bytes: &[u8]) -> Result<Self> {
        let (ever, lower) = Self::sparse_planes(bytes)?;
        let mut full = [0; 217];
        full[..96].copy_from_slice(&write_planes(ever));
        full[96..192].copy_from_slice(&write_planes(lower));
        full[192..].copy_from_slice(&bytes[bytes.len() - 25..]);
        Self::decode(&full)
    }
    /// Like may_match_compact_verified, requires full prior validation in the
    /// same pinned snapshot. This path still checks every sparse mask's shape.
    pub fn may_match_sparse_verified(bytes: &[u8], q: &CompiledFragment) -> Result<bool> {
        let (ever, lower) = Self::sparse_planes(bytes)?;
        Ok(q.possible(ever, lower))
    }
    pub fn may_match_ever(bytes: &[u8], q: &CompiledFragment) -> Result<bool> {
        Ok(q.possible(read_planes(bytes)?, [0; 12]))
    }
    pub fn may_match_masks(bytes: &[u8], q: &CompiledFragment) -> Result<bool> {
        if bytes.len() != 192 {
            return Err(Error::Corrupt("mask summary size".into()));
        }
        let ever = read_planes(&bytes[..96])?;
        let always = read_planes(&bytes[96..])?;
        if ever.iter().zip(always).any(|(e, a)| a & !e != 0) {
            return Err(Error::Corrupt("mask subset".into()));
        }
        Ok(q.possible(ever, always))
    }
    /// The existing material/pawn/turn bounds are retained by compact encoding.
    pub fn may_match_pattern(&self, p: &Pattern) -> Result<bool> {
        p.validate()?;
        Ok(self.0.possible(p))
    }
}
/// All-variation early union by relative move label, with the initial FEN
/// label retained for conversion. Duplicate branch roots do not affect union.
#[derive(Clone, Debug)]
pub struct EarlySummary {
    start: u16,
    ever: [u64; 12],
}
impl EarlySummary {
    pub const VERSION: u32 = 1;
    pub const BYTES: usize = 98;
    pub fn build(g: &Game, c: &Cancel) -> Result<(FragmentSummary, Self)> {
        let b = g.start.board()?;
        let start = b.fullmove_number();
        let black = u32::from(b.turn() == Color::Black);
        let mut early = Self {
            start,
            ever: [0; 12],
        };
        let mut full = reach::Reach::default();
        walk(g, Scope::AllVariations, c, |k, h| {
            full.observe(&k);
            let label = if h.ply == 0 {
                1
            } else {
                1 + (h.ply - 1 + black) / 2
            };
            if label <= EARLY_LABELS {
                for (v, p) in early.ever.iter_mut().zip(k.pieces()) {
                    *v |= p;
                }
            }
            Ok(())
        })?;
        Ok((FragmentSummary(full), early))
    }
    pub fn encode(&self) -> [u8; 98] {
        let mut out = [0; 98];
        out[..2].copy_from_slice(&self.start.to_le_bytes());
        out[2..].copy_from_slice(&write_planes(self.ever));
        out
    }
    pub fn decode(b: &[u8]) -> Result<Self> {
        if b.len() != 98 {
            return Err(Error::Corrupt("early summary size".into()));
        }
        let start = u16::from_le_bytes(b[..2].try_into().unwrap());
        if start == 0 {
            return Err(Error::Corrupt("zero FEN label".into()));
        }
        Ok(Self {
            start,
            ever: read_planes(&b[2..])?,
        })
    }
    /// Encode the early union as a subset of the full ever mask. The bound
    /// includes the two-byte FEN label. An empty extension is an explicit
    /// fallback, never evidence of absence. Both inputs must describe the
    /// same validated game tree.
    pub fn encode_subset(&self, full: &FragmentSummary, cap: usize) -> Result<Vec<u8>> {
        if ![16, 32, 64, 98].contains(&cap) {
            return Err(invalid("early subset cap"));
        }
        let ever = read_planes(&full.encode()[..96])?;
        if ever.iter().zip(self.ever).any(|(e, a)| a & !e != 0) {
            return Err(Error::Corrupt("early union not a subset".into()));
        }
        let n = bit_count(&ever).div_ceil(8);
        if n + 2 > cap {
            return Ok(vec![]);
        }
        let mut out = self.start.to_le_bytes().to_vec();
        out.extend(pack_lower(ever, self.ever));
        Ok(out)
    }
    pub fn decode_subset(bytes: &[u8], full: &FragmentSummary, cap: usize) -> Result<Option<Self>> {
        if ![16, 32, 64, 98].contains(&cap) {
            return Err(invalid("early subset cap"));
        }
        if bytes.is_empty() {
            return Ok(None);
        }
        if bytes.len() < 2 || bytes.len() > cap {
            return Err(Error::Corrupt("early subset size".into()));
        }
        let start = u16::from_le_bytes(bytes[..2].try_into().unwrap());
        if start == 0 {
            return Err(Error::Corrupt("zero FEN label".into()));
        }
        let ever = read_planes(&full.encode()[..96])?;
        let early = unpack_lower(ever, &bytes[2..])?;
        Ok(Some(Self { start, ever: early }))
    }
    /// The sparse record is self-delimiting; append a bounded subset without
    /// an extra length field. cap=98 is the complete raw early extension.
    pub fn encode_sparse_early(&self, full: &FragmentSummary, cap: usize) -> Result<Vec<u8>> {
        let mut out = full.encode_sparse();
        if cap == 98 {
            out.extend_from_slice(&self.encode());
        } else {
            out.extend(self.encode_subset(full, cap)?);
        }
        Ok(out)
    }
    /// Parse the self-delimiting sparse base without expanding its extension.
    fn sparse_early_parts(bytes: &[u8], cap: usize) -> Result<(&[u8], &[u8])> {
        if ![16, 32, 64, 98].contains(&cap) || bytes.len() < 123 {
            return Err(Error::Corrupt("sparse early length".into()));
        }
        let flags = u16::from_le_bytes(bytes[96..98].try_into().unwrap());
        let n = 123 + 8 * flags.count_ones() as usize;
        if flags >> 12 != 0 || n > bytes.len() {
            return Err(Error::Corrupt("sparse early flags".into()));
        }
        let (base, tail) = bytes.split_at(n);
        if tail.len() > cap || cap == 98 && tail.len() != 98 || !tail.is_empty() && tail.len() < 2 {
            return Err(Error::Corrupt("early extension shape".into()));
        }
        Ok((base, tail))
    }
    /// Only expand the early projection for eligible windows and candidates.
    /// Full semantic validation is performed by the owning store's seal.
    pub fn sparse_early_may_match(bytes: &[u8], cap: usize, q: &CompiledFragment) -> Result<bool> {
        let (base, tail) = Self::sparse_early_parts(bytes, cap)?;
        // Directly evaluate the same validated sparse planes. Avoid expanding
        // to the 217-byte representation and decoding it a second time.
        let (ever, lower) = FragmentSummary::sparse_planes(base)?;
        let bounds = &base[base.len() - 25..];
        if bounds[24] == 0
            || bounds[24] > 3
            || (0..12).any(|i| {
                bounds[i] > bounds[12 + i]
                    || u32::from(bounds[i]) < lower[i].count_ones()
                    || u32::from(bounds[12 + i]) > ever[i].count_ones()
            })
        {
            return Err(Error::Corrupt("reach record bounds".into()));
        }
        if !q.possible(ever, lower) {
            return Ok(false);
        }
        if tail.is_empty() {
            return Ok(true);
        }
        let label = u16::from_le_bytes([tail[0], tail[1]]);
        if label == 0 {
            return Err(Error::Corrupt("zero FEN label".into()));
        }
        let start = if q.query.numbering == MoveNumbering::Relative {
            1
        } else {
            u32::from(label)
        };
        let last = u32::from(q.query.last);
        if last < start {
            return Ok(false);
        }
        if last >= start + EARLY_LABELS {
            return Ok(true);
        }
        let e = if cap == 98 {
            Self::decode(tail)?
        } else {
            Self {
                start: label,
                ever: unpack_lower(ever, &tail[2..])?,
            }
        };
        Ok(e.may_match(q).unwrap_or(true))
    }
    /// Experimental material bounds from the already stored sparse/early
    /// record. Missing early extension is a conservative full-game fallback.
    pub fn sparse_material_possible(
        bytes: &[u8],
        cap: usize,
        q: &crate::material_experiment::CompiledMaterial,
        early: bool,
    ) -> Result<bool> {
        let (base, tail) = Self::sparse_early_parts(bytes, cap)?;
        let (ever, always) = FragmentSummary::sparse_planes(base)?;
        let counts = &base[base.len() - 25..];
        if counts[24] == 0
            || counts[24] > 3
            || (0..12).any(|i| {
                counts[i] > counts[12 + i]
                    || u32::from(counts[i]) < always[i].count_ones()
                    || u32::from(counts[12 + i]) > ever[i].count_ones()
            })
        {
            return Err(Error::Corrupt("material summary bounds".into()));
        }
        let mut b = crate::material_experiment::Bounds {
            min: std::array::from_fn(|i| i16::from(counts[i])),
            max: std::array::from_fn(|i| i16::from(counts[i + 12])),
            ever,
            always,
        };
        if !q.may_match(&b) {
            return Ok(false);
        }
        if !early || tail.is_empty() {
            return Ok(true);
        }
        let label = u16::from_le_bytes([tail[0], tail[1]]);
        if label == 0 {
            return Err(Error::Corrupt("zero FEN label".into()));
        }
        let start = match q.query().numbering {
            MoveNumbering::Fen => u32::from(label),
            MoveNumbering::Relative => 1,
        };
        let last = u32::from(q.query().last);
        if last < start {
            return Ok(false);
        }
        if last >= start + EARLY_LABELS {
            return Ok(true);
        }
        let e = if cap == 98 {
            Self::decode(tail)?.ever
        } else {
            unpack_lower(ever, &tail[2..])?
        };
        b.intersect_early(e);
        Ok(q.may_match(&b))
    }
    pub fn sparse_early_base(bytes: &[u8], cap: usize) -> Result<FragmentSummary> {
        FragmentSummary::decode_sparse(Self::sparse_early_parts(bytes, cap)?.0)
    }
    pub fn decode_sparse_early(
        bytes: &[u8],
        cap: usize,
    ) -> Result<(FragmentSummary, Option<Self>)> {
        if bytes.len() < 123 {
            return Err(Error::Corrupt("sparse early length".into()));
        }
        let flags = u16::from_le_bytes(bytes[96..98].try_into().unwrap());
        if flags >> 12 != 0 {
            return Err(Error::Corrupt("sparse early flags".into()));
        }
        let n = 123 + 8 * flags.count_ones() as usize;
        let full = FragmentSummary::decode_sparse(
            bytes
                .get(..n)
                .ok_or_else(|| Error::Corrupt("sparse early record".into()))?,
        )?;
        let tail = &bytes[n..];
        let early = if cap == 98 {
            Some(Self::decode(tail)?)
        } else {
            Self::decode_subset(tail, &full, cap)?
        };
        if let Some(e) = &early {
            let ever = read_planes(&full.encode()[..96])?;
            if ever.iter().zip(e.ever).any(|(a, b)| b & !a != 0) {
                return Err(Error::Corrupt("early union not a subset".into()));
            }
        }
        Ok((full, early))
    }
    /// None means the requested window extends past coverage: no rejection.
    /// A true result is still only a candidate, never a membership proof.
    pub fn may_match(&self, q: &CompiledFragment) -> Option<bool> {
        let start = match q.query.numbering {
            MoveNumbering::Relative => 1,
            MoveNumbering::Fen => u32::from(self.start),
        };
        let last = u32::from(q.query.last);
        if last < start {
            return Some(false);
        }
        if last >= start + EARLY_LABELS {
            return None;
        }
        Some(q.possible(self.ever, [0; 12]))
    }
}
