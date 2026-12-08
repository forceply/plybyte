//! Private compact supplemental record facts (row version 3).
//! Explicit codes and little endian integers; no public serde representation.
//! Legacy row versions are decoded separately in stored_metadata.
use chessdb::{metadata::*, query::Snapshot, record::Error, GameId};
type Result<T> = std::result::Result<T, Error>;
const MAX: usize = 16 * 1024 * 1024;
fn corrupt() -> Error {
    Error::Corrupt("supplement wire".into())
}
fn invalid() -> Error {
    Error::Invalid("supplement wire".into())
}
fn tag<T>(f: Fact<T>) -> u8 {
    match f {
        Fact::Unsupported => 0,
        Fact::Missing => 1,
        Fact::Undecodable => 2,
        Fact::Value(_) => 3,
    }
}
fn rating_kind(k: RatingKind) -> Result<u8> {
    let system = match k.system {
        RatingSystem::Elo => 0,
        RatingSystem::Generic => 1,
        RatingSystem::Iccf => 2,
        RatingSystem::Uscf => 3,
        RatingSystem::Dwz => 4,
        RatingSystem::Ecf => 5,
        _ => return Err(Error::Unsupported("rating system")),
    };
    let cat = match k.category {
        RatingCategory::Unspecified => 0,
        RatingCategory::Classical => 1,
        RatingCategory::Rapid => 2,
        RatingCategory::Blitz => 3,
        RatingCategory::Correspondence => 4,
        _ => return Err(Error::Unsupported("rating category")),
    };
    Ok(system * 5 + cat)
}
fn decode_kind(k: u8) -> Result<RatingKind> {
    let system = match k / 5 {
        0 => RatingSystem::Elo,
        1 => RatingSystem::Generic,
        2 => RatingSystem::Iccf,
        3 => RatingSystem::Uscf,
        4 => RatingSystem::Dwz,
        5 => RatingSystem::Ecf,
        _ => return Err(corrupt()),
    };
    let category = [
        RatingCategory::Unspecified,
        RatingCategory::Classical,
        RatingCategory::Rapid,
        RatingCategory::Blitz,
        RatingCategory::Correspondence,
    ][usize::from(k % 5)];
    Ok(RatingKind { system, category })
}
const TEXT: [TextField; 16] = [
    TextField::White,
    TextField::Black,
    TextField::Event,
    TextField::Site,
    TextField::Eco,
    TextField::Round,
    TextField::Annotator,
    TextField::Source,
    TextField::WhiteLastName,
    TextField::WhiteFirstName,
    TextField::BlackLastName,
    TextField::BlackFirstName,
    TextField::AnalysisTitle,
    TextField::AnalysisAuthor,
    TextField::GuidingTextTitle,
    TextField::GuidingTextBody,
];
fn put_len(out: &mut Vec<u8>, n: usize) -> Result<()> {
    out.extend(
        u32::try_from(n)
            .map_err(|_| Error::ResourceLimit)?
            .to_le_bytes(),
    );
    Ok(())
}
fn put_blob(out: &mut Vec<u8>, b: &[u8]) -> Result<()> {
    if b.len() > MAX.saturating_sub(out.len()).saturating_sub(4) {
        return Err(Error::ResourceLimit);
    }
    put_len(out, b.len())?;
    out.extend(b);
    Ok(())
}
/// Append directly to a caller-owned output; no intermediate serialization.
pub(crate) fn encode(out: &mut Vec<u8>, a: &AdditionalMetadata) -> Result<()> {
    if !a.valid() {
        return Err(invalid());
    }
    out.push(
        tag(a.event_date)
            | tag(a.award_method) << 2
            | tag(a.counts[0]) << 4
            | tag(a.counts[1]) << 6,
    );
    if let Fact::Value(d) = a.event_date {
        out.extend(d.year.to_le_bytes());
        out.extend([d.month.unwrap_or(0), d.day.unwrap_or(0)]);
    }
    if let Fact::Value(m) = a.award_method {
        out.push(match m {
            AwardMethod::NonForfeit => 0,
            AwardMethod::Forfeit => 1,
            _ => return Err(Error::Unsupported("award method")),
        });
    }
    for c in a.counts {
        if let Fact::Value(c) = c {
            out.extend(c.value.to_le_bytes());
            match c.precision {
                CountPrecision::Exact => out.push(0),
                CountPrecision::Unspecified => out.push(1),
                CountPrecision::Saturated => out.push(2),
                CountPrecision::Modulo(n) => {
                    out.push(3);
                    out.extend(n.get().to_le_bytes())
                }
                _ => return Err(Error::Unsupported("count precision")),
            }
        }
    }
    let Some(details) = a.details.as_deref() else {
        out.push(0);
        return if out.len() <= MAX {
            Ok(())
        } else {
            Err(Error::ResourceLimit)
        };
    };
    let rating_counts = details.ratings.each_ref().map(|rs| rs.facts().count());
    let flags = u8::from(rating_counts[0] != 0)
        | u8::from(rating_counts[1] != 0) << 1
        | u8::from(!details.provenance.is_empty()) << 2
        | u8::from(!details.undecodable_text.is_empty()) << 3;
    out.push(flags);
    for (rs, n) in details.ratings.iter().zip(rating_counts) {
        if n != 0 {
            out.push(u8::try_from(n).map_err(|_| Error::ResourceLimit)?);
            for r in rs.facts() {
                out.extend([rating_kind(r.kind)?, tag(r.value)]);
                if let Fact::Value(n) = r.value {
                    out.extend(n.to_le_bytes())
                }
            }
        }
    }
    if flags & 4 != 0 {
        put_len(out, details.provenance.len())?;
        for p in &details.provenance {
            let p = p.view();
            put_blob(out, p.namespace.as_bytes())?;
            put_blob(out, p.schema.as_bytes())?;
            out.extend(p.revision.to_le_bytes());
            out.push(u8::from(p.origin.is_some()) | u8::from(p.source_record.is_some()) << 1);
            if let Some(s) = p.origin {
                out.extend(s.source);
                out.extend(s.generation.to_le_bytes())
            }
            if let Some(id) = p.source_record {
                out.extend(id.0.to_le_bytes())
            }
            put_blob(out, p.bytes)?;
        }
    }
    if flags & 8 != 0 {
        put_len(out, details.undecodable_text.len())?;
        for f in &details.undecodable_text {
            out.push(
                TEXT.iter()
                    .position(|v| v == f)
                    .ok_or(Error::Unsupported("text field"))? as u8,
            );
        }
    }
    if out.len() > MAX {
        return Err(Error::ResourceLimit);
    }
    Ok(())
}
struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n).ok_or_else(corrupt)?;
        self.0 = b;
        Ok(a)
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn blob(&mut self) -> Result<&'a [u8]> {
        let n = self.u32()? as usize;
        self.take(n)
    }
    fn text(&mut self) -> Result<&'a str> {
        std::str::from_utf8(self.blob()?).map_err(|_| corrupt())
    }
    fn fact<T>(&mut self, tag: u8, read: impl FnOnce(&mut Self) -> Result<T>) -> Result<Fact<T>> {
        Ok(match tag {
            0 => Fact::Unsupported,
            1 => Fact::Missing,
            2 => Fact::Undecodable,
            3 => Fact::Value(read(self)?),
            _ => return Err(corrupt()),
        })
    }
}
pub(crate) fn decode(bytes: &[u8]) -> Result<AdditionalMetadata> {
    if bytes.len() > MAX {
        return Err(Error::ResourceLimit);
    }
    let mut r = Reader(bytes);
    let states = r.u8()?;
    let event_date = r.fact(states & 3, |r| {
        let year = r.u16()?;
        let month = r.u8()?;
        let day = r.u8()?;
        let date = PartialDate {
            year,
            month: (month != 0).then_some(month),
            day: (day != 0).then_some(day),
        };
        if !date.valid() {
            return Err(corrupt());
        }
        Ok(date)
    })?;
    let award_method = r.fact((states >> 2) & 3, |r| match r.u8()? {
        0 => Ok(AwardMethod::NonForfeit),
        1 => Ok(AwardMethod::Forfeit),
        _ => Err(corrupt()),
    })?;
    let mut counts = [Fact::Unsupported; 2];
    for (i, unit) in [CountUnit::Plies, CountUnit::FullMoves]
        .into_iter()
        .enumerate()
    {
        counts[i] = r.fact((states >> (4 + i * 2)) & 3, |r| {
            let value = r.u32()?;
            let precision = match r.u8()? {
                0 => CountPrecision::Exact,
                1 => CountPrecision::Unspecified,
                2 => CountPrecision::Saturated,
                3 => {
                    CountPrecision::Modulo(std::num::NonZeroU32::new(r.u32()?).ok_or_else(corrupt)?)
                }
                _ => return Err(corrupt()),
            };
            Ok(ReportedCount {
                value,
                unit,
                precision,
            })
        })?;
    }
    let flags = r.u8()?;
    if flags & !15 != 0 {
        return Err(corrupt());
    }
    if flags == 0 {
        let a = AdditionalMetadata {
            event_date,
            award_method,
            counts,
            details: None,
        };
        if !r.0.is_empty() || !a.valid() {
            return Err(corrupt());
        }
        return Ok(a);
    }
    decode_details(r, flags, event_date, award_method, counts)
}

// Keep the rich decoder off the scalar hot path without changing validation.
#[inline(never)]
fn decode_details(
    mut r: Reader<'_>,
    flags: u8,
    event_date: Fact<PartialDate>,
    award_method: Fact<AwardMethod>,
    counts: [Fact<ReportedCount>; 2],
) -> Result<AdditionalMetadata> {
    let mut ratings = [SparseRatings::default(), SparseRatings::default()];
    for (i, rs) in ratings.iter_mut().enumerate() {
        if flags & (1 << i) != 0 {
            let n = usize::from(r.u8()?);
            if n == 0 || n > 29 || n > r.0.len() / 2 {
                return Err(corrupt());
            }
            let mut seen = 0u32;
            for _ in 0..n {
                let kind = decode_kind(r.u8()?)?;
                let t = r.u8()?;
                let bit = 1u32 << rating_kind(kind)?;
                if seen & bit != 0 {
                    return Err(corrupt());
                }
                seen |= bit;
                rs.set(kind, r.fact(t, Reader::u32)?)
                    .map_err(|_| corrupt())?;
            }
        }
    }
    let mut provenance = Vec::new();
    if flags & 4 != 0 {
        let n = r.u32()? as usize;
        // Two nonempty strings, their lengths, revision, flags, payload length.
        if n == 0 || n > r.0.len() / 17 {
            return Err(corrupt());
        }
        provenance
            .try_reserve_exact(n)
            .map_err(|_| Error::ResourceLimit)?;
        for _ in 0..n {
            let ns = r.text()?.to_owned();
            let schema = r.text()?.to_owned();
            let rev = r.u16()?;
            let f = r.u8()?;
            if f & !3 != 0 {
                return Err(corrupt());
            }
            let origin = if f & 1 != 0 {
                Some(Snapshot {
                    source: r.take(16)?.try_into().unwrap(),
                    generation: r.u64()?,
                })
            } else {
                None
            };
            let id = if f & 2 != 0 {
                Some(GameId(r.u64()?))
            } else {
                None
            };
            let mut p =
                SourceProvenance::new(ns, schema, rev, id, r.blob()?).map_err(|_| corrupt())?;
            if let Some(s) = origin {
                p = p.with_origin(s)
            }
            provenance.push(p);
        }
    }
    let mut undecodable_text = Vec::new();
    if flags & 8 != 0 {
        let n = r.u32()? as usize;
        if n == 0 {
            return Err(corrupt());
        }
        let fields = r.take(n)?;
        undecodable_text
            .try_reserve_exact(n)
            .map_err(|_| Error::ResourceLimit)?;
        for &f in fields {
            undecodable_text.push(*TEXT.get(usize::from(f)).ok_or_else(corrupt)?)
        }
    }
    let a = AdditionalMetadata {
        event_date,
        award_method,
        counts,
        details: Some(Box::new(MetadataDetails {
            ratings,
            provenance,
            undecodable_text,
        })),
    };
    if !r.0.is_empty() || !a.valid() {
        return Err(corrupt());
    }
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compact_golden_and_truncation() {
        let a = AdditionalMetadata {
            event_date: Fact::Missing,
            award_method: Fact::Value(AwardMethod::Forfeit),
            counts: [
                Fact::Unsupported,
                Fact::Value(ReportedCount {
                    value: 255,
                    unit: CountUnit::FullMoves,
                    precision: CountPrecision::Saturated,
                }),
            ],
            ..Default::default()
        };
        let mut b = vec![];
        encode(&mut b, &a).unwrap();
        assert_eq!(b, [0xcd, 1, 255, 0, 0, 0, 2, 0]);
        assert_eq!(decode(&b).unwrap(), a);
        for n in 0..b.len() {
            assert!(decode(&b[..n]).is_err())
        }
        b.push(0);
        assert!(decode(&b).is_err());
    }
    #[test]
    fn rich_facts_keep_every_state_and_source_context() {
        let mut a = AdditionalMetadata {
            event_date: Fact::Value(PartialDate {
                year: 65535,
                month: Some(12),
                day: Some(31),
            }),
            award_method: Fact::Undecodable,
            counts: [
                Fact::Value(ReportedCount {
                    value: 1023,
                    unit: CountUnit::Plies,
                    precision: CountPrecision::Modulo(std::num::NonZeroU32::new(1024).unwrap()),
                }),
                Fact::Missing,
            ],
            ..Default::default()
        };
        for k in 1..30 {
            a.details_mut().ratings[0]
                .set(
                    decode_kind(k).unwrap(),
                    match k % 4 {
                        0 => Fact::Value(u32::MAX),
                        1 => Fact::Missing,
                        2 => Fact::Undecodable,
                        _ => Fact::Unsupported,
                    },
                )
                .unwrap();
        }
        a.details_mut().provenance.push(
            SourceProvenance::new(
                "forceply.scidvault",
                "si4-index",
                1,
                Some(GameId(0)),
                &[3; 47],
            )
            .unwrap()
            .with_origin(Snapshot {
                source: [8; 16],
                generation: u64::MAX,
            }),
        );
        a.details_mut().undecodable_text.extend(TEXT);
        let mut b = vec![];
        encode(&mut b, &a).unwrap();
        assert_eq!(decode(&b).unwrap(), a);
        for n in 0..b.len() {
            assert!(decode(&b[..n]).is_err(), "{n}")
        }
        assert!(b.len() < bincode::serialized_size(&a).unwrap() as usize);
    }
}
