//! Private P0LAB record-facts wire codec. The legacy field order, enum
//! ordinals and kind prefix remain unchanged. The public logical metadata
//! contract does not contain these format-specific fields.
use chessdb::{
    metadata::{
        AdditionalMetadata, CountPrecision, CountUnit, EcoCode, EcoExtension, EcoScheme, Fact,
        ProvenanceSchema, ReportedCount, Score, SourceProvenance, TimeControls,
    },
    record::{
        records::{NameParts, RecordAttributes, RecordKind},
        Error, Game, Header,
    },
    GameId,
};
use plybyte_core::stored_time_controls;
use plybyte_index::advanced::records::RecordFacts;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Wire<N, S, A> {
    pub kind: RecordKind,
    pub source_record: Option<GameId>,
    pub source_game_id: Option<u64>,
    pub names: N,
    pub author: A,
    pub annotator: S,
    pub source: S,
    pub score: StoredScore,
    pub native_result_code: Option<u8>,
    pub eco: Option<(u16, u8)>,
    pub native_eco_code: Option<u16>,
    pub chess960: bool,
    pub moves: Option<u32>,
    pub round: Option<u32>,
    pub subround: Option<u32>,
    pub time_control_flags: Option<u8>,
}
pub(crate) type LegacyAttributes = Wire<[NameParts; 2], Option<String>, Option<NameParts>>;
pub(crate) type WireRef<'a> = Wire<&'a [NameParts; 2], &'a Option<String>, &'a Option<NameParts>>;

const NAMESPACE: &str = "io.github.itshak.cbvault";
const SCHEMA: &str = "record-facts";
static PROVENANCE_SCHEMA: ProvenanceSchema = ProvenanceSchema::new(NAMESPACE, SCHEMA, 1);
// Exceptional historical rows need the exact independently stored ECO tuple,
// not a reconstructed ChessBase value. This schema makes no claim about the
// original source driver. Both representations use the unchanged old row.
const LEGACY_NAMESPACE: &str = "io.github.forceply.plybyte";
const LEGACY_SCHEMA: &str = "legacy-record-facts";
static LEGACY_PROVENANCE: ProvenanceSchema =
    ProvenanceSchema::new(LEGACY_NAMESPACE, LEGACY_SCHEMA, 1);
fn decoded_eco(raw: Option<u16>) -> Option<(u16, u8)> {
    raw.filter(|n| (128..=64127).contains(n))
        .map(|n| (n / 128 - 1, (n % 128) as u8))
}
#[derive(Default)]
struct Evidence {
    source_record: Option<GameId>,
    source_game_id: Option<u64>,
    result: Option<u8>,
    eco: Option<u16>,
    flags: Option<u8>,
    exact_eco: Option<Option<(u16, u8)>>,
}
impl Evidence {
    fn decode(p: Option<&SourceProvenance>) -> Result<Self, Error> {
        let Some(p) = p else {
            return Ok(Self::default());
        };
        let legacy = p.matches(LEGACY_NAMESPACE, LEGACY_SCHEMA, 1);
        if !legacy && !p.matches(NAMESPACE, SCHEMA, 1) {
            return Err(Error::Unsupported(
                "provenance schema in existing PlyByte format",
            ));
        }
        let bytes = p.bytes();
        if bytes.len() != if legacy { 17 } else { 13 } {
            return Err(Error::Invalid("record provenance length".into()));
        }
        let b = &bytes[..13];
        let exact_eco = if legacy {
            match bytes[13] {
                0 if bytes[14..17] == [0, 0, 0] => Some(None),
                1 => Some(Some((
                    u16::from_le_bytes([bytes[14], bytes[15]]),
                    bytes[16],
                ))),
                _ => return Err(Error::Invalid("legacy ECO tuple evidence".into())),
            }
        } else {
            None
        };
        let mask = b[0];
        if mask & !15 != 0
            || mask & 1 == 0 && b[1..9].iter().any(|&x| x != 0)
            || mask & 2 == 0 && b[9] != 0
            || mask & 4 == 0 && b[10..12] != [0, 0]
            || mask & 8 == 0 && b[12] != 0
        {
            return Err(Error::Invalid("noncanonical CBVault provenance".into()));
        }
        Ok(Self {
            source_record: p.source_record(),
            source_game_id: (mask & 1 != 0)
                .then(|| u64::from_le_bytes(b[1..9].try_into().unwrap())),
            result: (mask & 2 != 0).then_some(b[9]),
            eco: (mask & 4 != 0).then(|| u16::from_le_bytes(b[10..12].try_into().unwrap())),
            flags: (mask & 8 != 0).then_some(b[12]),
            exact_eco,
        })
    }
    fn encode(self) -> Result<Option<SourceProvenance>, Error> {
        let mut b = [0u8; 17];
        if let Some(n) = self.source_game_id {
            b[0] |= 1;
            b[1..9].copy_from_slice(&n.to_le_bytes());
        }
        if let Some(n) = self.result {
            b[0] |= 2;
            b[9] = n;
        }
        if let Some(n) = self.eco {
            b[0] |= 4;
            b[10..12].copy_from_slice(&n.to_le_bytes());
        }
        if let Some(n) = self.flags {
            b[0] |= 8;
            b[12] = n;
        }
        if let Some(exact) = self.exact_eco {
            if let Some((code, sub)) = exact {
                b[13] = 1;
                b[14..16].copy_from_slice(&code.to_le_bytes());
                b[16] = sub;
            }
            return SourceProvenance::from_static(&LEGACY_PROVENANCE, self.source_record, &b)
                .map(Some);
        }
        if b[0] == 0 && self.source_record.is_none() {
            return Ok(None);
        }
        SourceProvenance::from_static(&PROVENANCE_SCHEMA, self.source_record, &b[..13]).map(Some)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum StoredScore {
    WhiteWin,
    BlackWin,
    Draw,
    BothLost,
    Unfinished,
    Unknown,
}
impl StoredScore {
    fn of(s: Fact<Score>) -> Self {
        match s {
            Fact::Value(Score::WhiteWin) => Self::WhiteWin,
            Fact::Value(Score::BlackWin) => Self::BlackWin,
            Fact::Value(Score::Draw) => Self::Draw,
            Fact::Value(Score::BothLost) => Self::BothLost,
            Fact::Value(Score::Unfinished) => Self::Unfinished,
            _ => Self::Unknown,
        }
    }
}
fn score_fact(score: StoredScore, raw: Option<u8>) -> Fact<Score> {
    match score {
        StoredScore::WhiteWin => Fact::Value(Score::WhiteWin),
        StoredScore::BlackWin => Fact::Value(Score::BlackWin),
        StoredScore::Draw => Fact::Value(Score::Draw),
        StoredScore::BothLost => Fact::Value(Score::BothLost),
        StoredScore::Unfinished => Fact::Value(Score::Unfinished),
        StoredScore::Unknown if raw.is_none() || raw == Some(3) => Fact::Missing,
        StoredScore::Unknown => Fact::Undecodable,
    }
}
fn eco_fact(kind: RecordKind, value: Option<(u16, u8)>, raw: Option<u16>) -> Fact<EcoCode> {
    if kind != RecordKind::Game {
        return Fact::Missing;
    }
    if let Some((code, sub)) = value {
        return Fact::Value(EcoCode {
            code,
            extension: Some(EcoExtension {
                scheme: EcoScheme::ChessBase,
                subdivision: sub,
            }),
        });
    }
    // The original CBVault ECO encoding: 0 absent, 128..64127 code,
    // 64576..65535 Chess960; the gaps are invalid. This is a legacy codec
    // migration, never a portable ChessDB interpretation.
    if raw.is_some_and(|n| n != 0 && !(128..=64127).contains(&n) && n < 64576) {
        Fact::Undecodable
    } else {
        Fact::Missing
    }
}
fn time_fact(flags: Option<u8>) -> Fact<TimeControls> {
    flags.map_or(Fact::Missing, |n| Fact::Value(stored_time_controls(n)))
}

/// Borrowed old-wire projection for exact idempotent request digests.
/// Reject a value the old row cannot represent rather than silently lose it.
pub(crate) fn wire_ref(a: &RecordAttributes, result: Fact<Score>) -> Result<WireRef<'_>, Error> {
    let legacy_count = match a.additional.as_deref() {
        None => None,
        Some(m)
            if m.event_date == Fact::Unsupported
                && m.award_method == Fact::Unsupported
                && m.details.is_none()
                && m.counts[0] == Fact::Unsupported =>
        {
            match m.counts[1] {
                Fact::Value(ReportedCount {
                    value,
                    unit: CountUnit::FullMoves,
                    precision: CountPrecision::Unspecified,
                }) => Some(value),
                _ => {
                    return Err(Error::Unsupported(
                        "additional metadata in existing PlyByte format",
                    ))
                }
            }
        }
        _ => {
            return Err(Error::Unsupported(
                "additional metadata in existing PlyByte format",
            ))
        }
    };
    if a.provenance
        .as_ref()
        .is_some_and(|p| p.view().origin.is_some())
    {
        return Err(Error::Unsupported(
            "additional metadata in existing PlyByte format",
        ));
    }
    if matches!(a.eco, Fact::Value(e) if e.code > 499 || e.extension.is_some_and(|n| !n.valid()))
        || matches!(a.time_controls, Fact::Value(t) if !t.valid())
    {
        return Err(Error::Invalid("invalid semantic metadata".into()));
    }
    let p = Evidence::decode(a.provenance.as_ref())?;
    let score = StoredScore::of(result);
    if score_fact(score, p.result) != result || time_fact(p.flags) != a.time_controls {
        return Err(Error::Unsupported(
            "semantic fact in existing PlyByte format",
        ));
    }
    let eco = if let Some(exact) = p.exact_eco {
        exact
    } else {
        match a.eco {
            Fact::Value(EcoCode {
                code,
                extension:
                    Some(EcoExtension {
                        scheme: EcoScheme::ChessBase,
                        subdivision: sub,
                    }),
            }) => Some((code, sub)),
            Fact::Missing | Fact::Undecodable => {
                // Older CBVault imports retained the structured value even for
                // analysis records; keep those bytes when reconstructing.
                decoded_eco(p.eco)
            }
            _ => return Err(Error::Unsupported("ECO in existing PlyByte format")),
        }
    };
    if eco_fact(a.kind, eco, p.eco) != a.eco {
        return Err(Error::Unsupported("ECO fact in existing PlyByte format"));
    }
    Ok(Wire {
        kind: a.kind,
        source_record: p.source_record,
        source_game_id: p.source_game_id,
        names: &a.names,
        author: &a.author,
        annotator: &a.annotator,
        source: &a.source,
        score,
        native_result_code: p.result,
        eco,
        native_eco_code: p.eco,
        chess960: a.chess960,
        moves: legacy_count,
        round: a.round,
        subround: a.subround,
        time_control_flags: p.flags,
    })
}
impl LegacyAttributes {
    #[allow(clippy::result_large_err)]
    fn try_from_logical(
        a: RecordAttributes,
        result: Fact<Score>,
    ) -> Result<Self, (RecordAttributes, Error)> {
        let w = match wire_ref(&a, result) {
            Ok(w) => w,
            Err(e) => return Err((a, e)),
        };
        let (
            kind,
            source_record,
            source_game_id,
            score,
            native_result_code,
            eco,
            native_eco_code,
            chess960,
            moves,
            round,
            subround,
            time_control_flags,
        ) = (
            w.kind,
            w.source_record,
            w.source_game_id,
            w.score,
            w.native_result_code,
            w.eco,
            w.native_eco_code,
            w.chess960,
            w.moves,
            w.round,
            w.subround,
            w.time_control_flags,
        );
        Ok(Self {
            kind,
            source_record,
            source_game_id,
            names: a.names,
            author: a.author,
            annotator: a.annotator,
            source: a.source,
            score,
            native_result_code,
            eco,
            native_eco_code,
            chess960,
            moves,
            round,
            subround,
            time_control_flags,
        })
    }
    pub fn into_logical(self) -> Result<RecordAttributes, Error> {
        self.into_logical_with(None)
    }
    fn into_logical_with(
        self,
        additional: Option<Box<AdditionalMetadata>>,
    ) -> Result<RecordAttributes, Error> {
        let eco = eco_fact(self.kind, self.eco, self.native_eco_code);
        let reconstructed = match eco {
            Fact::Value(EcoCode {
                code,
                extension:
                    Some(EcoExtension {
                        scheme: EcoScheme::ChessBase,
                        subdivision: sub,
                    }),
            }) => Some((code, sub)),
            _ => decoded_eco(self.native_eco_code),
        };
        let provenance = Evidence {
            source_record: self.source_record,
            source_game_id: self.source_game_id,
            result: self.native_result_code,
            eco: self.native_eco_code,
            flags: self.time_control_flags,
            exact_eco: (reconstructed != self.eco).then_some(self.eco),
        }
        .encode()?;
        let time_controls = time_fact(self.time_control_flags);
        Ok(RecordAttributes {
            kind: self.kind,
            names: self.names,
            author: self.author,
            annotator: self.annotator,
            source: self.source,
            eco,
            chess960: self.chess960,
            round: self.round,
            subround: self.subround,
            time_controls,
            provenance,
            additional: additional.or_else(|| {
                self.moves.map(|value| {
                    Box::new(AdditionalMetadata {
                        counts: [
                            Fact::Unsupported,
                            Fact::Value(ReportedCount {
                                value,
                                unit: CountUnit::FullMoves,
                                precision: CountPrecision::Unspecified,
                            }),
                        ],
                        ..Default::default()
                    })
                })
            }),
        })
    }
    #[cfg(test)]
    pub fn from_logical(a: RecordAttributes, result: Fact<Score>) -> Result<Self, Error> {
        Self::try_from_logical(a, result).map_err(|(_, e)| e)
    }
    #[cfg(test)]
    pub fn authored(g: &Game) -> Result<Self, Error> {
        Self::from_logical(RecordAttributes::authored(g)?, g.header.result)
    }
    pub fn validate_playable(&self, g: &Game) -> Result<(), Error> {
        if !matches!(self.kind, RecordKind::Game | RecordKind::Analysis)
            || self.chess960 != g.start.board()?.is_chess960()
        {
            return Err(Error::Invalid("stored record kind or variant".into()));
        }
        if self.result() != g.header.result {
            return Err(Error::Invalid("stored record score mismatch".into()));
        }
        Ok(())
    }
    pub fn result(&self) -> Fact<Score> {
        score_fact(self.score, self.native_result_code)
    }
    pub fn facts(&self, mut header: Header) -> RecordFacts {
        header.result = self.result();
        RecordFacts {
            kind: self.kind,
            header,
            names: self.names.clone(),
            annotator: self.annotator.clone(),
            source: self.source.clone(),
            eco: self.eco,
            chess960: self.chess960,
            moves: self.moves,
            round: self.round,
            subround: self.subround,
            time_control: None,
            time_control_flags: self.time_control_flags,
        }
    }
}

/// Extended record-facts rows preserve the semantic metadata itself. The
/// leading kind is the existing four-byte scope projection. 0xfe cannot
/// be a legacy Option discriminant (source_record follows kind).
const EXTENDED_TAG: u8 = 0xfe;
const LEGACY_EXTENDED_VERSION: u8 = 1;
const EXTENDED_VERSION: u8 = 4;
const LEGACY_SUPPLEMENT_VERSION: u8 = 2;
const SUPPLEMENT_VERSION: u8 = 3;
const MAX_FACTS: usize = 16 * 1024 * 1024;
#[derive(Serialize, Deserialize)]
struct OldSupplement {
    event_date: Fact<chessdb::metadata::PartialDate>,
    award_method: Fact<chessdb::metadata::AwardMethod>,
    ratings: [Vec<chessdb::metadata::Rating>; 2],
    counts: [Fact<ReportedCount>; 2],
    provenance: Vec<SourceProvenance>,
    undecodable_text: Vec<chessdb::metadata::TextField>,
}
impl OldSupplement {
    fn logical(self) -> Result<AdditionalMetadata, Error> {
        let mut value = AdditionalMetadata {
            event_date: self.event_date,
            award_method: self.award_method,
            counts: self.counts,
            ..Default::default()
        };
        for (i, entries) in self.ratings.into_iter().enumerate() {
            let mut seen = std::collections::HashSet::new();
            for rating in entries {
                if rating.kind == chessdb::metadata::RatingKind::ELO
                    || !seen.insert(rating.kind)
                    || rating.value == Fact::Value(0)
                {
                    return Err(Error::Corrupt("invalid legacy rating".into()));
                }
                if rating.value != Fact::Unsupported {
                    value.details_mut().ratings[i].set(rating.kind, rating.value)?;
                }
            }
        }
        if !self.provenance.is_empty() || !self.undecodable_text.is_empty() {
            let details = value.details_mut();
            details.provenance = self.provenance;
            details.undecodable_text = self.undecodable_text;
        }
        if !value.valid() {
            return Err(Error::Corrupt("legacy supplement".into()));
        }
        Ok(value)
    }
}
/// Frozen version-one private row layout, not a public compatibility API.
/// Source evidence and all explicit availability states survive projection.
#[derive(Serialize, Deserialize)]
struct OldExtended {
    result: Fact<Score>,
    attributes: OldAttributes,
}
#[derive(Serialize, Deserialize)]
struct OldAttributes {
    kind: RecordKind,
    names: [NameParts; 2],
    author: Option<NameParts>,
    annotator: Option<String>,
    source: Option<String>,
    eco: Fact<EcoCode>,
    chess960: bool,
    moves: Option<u32>,
    round: Option<u32>,
    subround: Option<u32>,
    time_controls: Fact<TimeControls>,
    provenance: Option<SourceProvenance>,
    additional: Option<Box<OldSupplement>>,
}
fn merge_legacy_count(extra: &mut AdditionalMetadata, moves: Option<u32>) -> Result<(), Error> {
    if let Some(value) = moves {
        match extra.counts[1] {
            Fact::Unsupported => {
                extra.counts[1] = Fact::Value(ReportedCount {
                    value,
                    unit: CountUnit::FullMoves,
                    precision: CountPrecision::Unspecified,
                });
            }
            Fact::Value(c) if c.value != value => {
                return Err(Error::Corrupt(
                    "conflicting historical reported count".into(),
                ));
            }
            _ => {}
        }
    }
    Ok(())
}
impl OldExtended {
    fn logical(self) -> Result<ExtendedAttributes, Error> {
        let a = self.attributes;
        let mut additional = a
            .additional
            .map(|v| v.logical().map(Box::new))
            .transpose()?;
        if a.moves.is_some() {
            merge_legacy_count(additional.get_or_insert_with(Default::default), a.moves)?;
        }
        if additional
            .as_ref()
            .is_some_and(|v| !v.valid_for_record(self.result))
        {
            return Err(Error::Corrupt("legacy extended metadata".into()));
        }
        Ok(ExtendedAttributes {
            result: self.result,
            attributes: RecordAttributes {
                kind: a.kind,
                names: a.names,
                author: a.author,
                annotator: a.annotator,
                source: a.source,
                eco: a.eco,
                chess960: a.chess960,
                round: a.round,
                subround: a.subround,
                time_controls: a.time_controls,
                provenance: a.provenance,
                additional,
            },
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ExtendedAttributes {
    result: Fact<Score>,
    attributes: RecordAttributes,
}
// The large legacy arm is deliberately inline to avoid allocating on
// every ordinary metadata decode. Extended records are exceptional.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum StoredAttributes {
    Legacy(LegacyAttributes),
    Supplemented(Box<(LegacyAttributes, AdditionalMetadata)>),
    Extended(Box<ExtendedAttributes>),
}
impl StoredAttributes {
    pub fn from_logical(a: RecordAttributes, result: Fact<Score>) -> Result<Self, Error> {
        if a.additional.is_some() {
            if let Ok(w) = wire_ref(&a, result) {
                let legacy_count = w.moves;
                let mut a = a;
                a.additional = None;
                let mut legacy =
                    LegacyAttributes::try_from_logical(a, result).map_err(|(_, e)| e)?;
                legacy.moves = legacy_count;
                return Ok(Self::Legacy(legacy));
            }
        }
        let mut a = a;
        let additional = a.additional.take();
        match LegacyAttributes::try_from_logical(a, result) {
            Ok(a) => Ok(match additional {
                Some(extra) => Self::Supplemented(Box::new((a, *extra))),
                None => Self::Legacy(a),
            }),
            Err((mut a, Error::Unsupported(_))) => {
                a.additional = additional;
                Ok(Self::Extended(Box::new(ExtendedAttributes {
                    result,
                    attributes: a,
                })))
            }
            Err((_, e)) => Err(e),
        }
    }
    pub fn authored(g: &Game) -> Result<Self, Error> {
        Self::from_logical(RecordAttributes::authored(g)?, g.header.result)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        Self::decode_mode(bytes, true)
    }
    pub fn decode_indexed(bytes: &[u8]) -> Result<Self, Error> {
        Self::decode_mode(bytes, false)
    }
    fn decode_mode(bytes: &[u8], full: bool) -> Result<Self, Error> {
        use bincode::Options;
        if bytes.len() < 5 || bytes.len() > MAX_FACTS {
            return Err(Error::Corrupt("record facts length".into()));
        }
        if bytes[4] == EXTENDED_TAG {
            return Self::decode_extended(bytes, full);
        }
        bincode::DefaultOptions::new()
            .with_fixint_encoding()
            .with_limit(MAX_FACTS as u64)
            .reject_trailing_bytes()
            .deserialize(bytes)
            .map(Self::Legacy)
            .map_err(|e| Error::Corrupt(e.to_string()))
    }

    // Keep all versioned metadata deserializers out of the ordinary
    // legacy-row frame. This does not change the format or validation.
    #[inline(never)]
    fn decode_extended(bytes: &[u8], full: bool) -> Result<Self, Error> {
        use bincode::Options;
        let options = bincode::DefaultOptions::new()
            .with_fixint_encoding()
            .with_limit(MAX_FACTS as u64)
            .reject_trailing_bytes();
        let kind: RecordKind =
            bincode::deserialize(&bytes[..4]).map_err(|e| Error::Corrupt(e.to_string()))?;
        if matches!(
            bytes.get(5),
            Some(&SUPPLEMENT_VERSION | &LEGACY_SUPPLEMENT_VERSION)
        ) {
            let flags = *bytes
                .get(6)
                .ok_or_else(|| Error::Corrupt("missing facts flags".into()))?;
            if flags > 1 {
                return Err(Error::Corrupt("unknown facts flags".into()));
            }
            let len = bytes
                .get(7..11)
                .ok_or_else(|| Error::Corrupt("missing facts length".into()))?;
            let len = u32::from_le_bytes(len.try_into().unwrap()) as usize;
            let end = 11usize.checked_add(len).ok_or(Error::ResourceLimit)?;
            let prefix = bytes
                .get(11..end)
                .ok_or_else(|| Error::Corrupt("truncated legacy facts".into()))?;
            let legacy: LegacyAttributes = options
                .deserialize(prefix)
                .map_err(|e| Error::Corrupt(e.to_string()))?;
            if legacy.kind != kind {
                return Err(Error::Corrupt("record facts kind mismatch".into()));
            }
            if !full && flags == 0 {
                return Ok(Self::Legacy(legacy));
            }
            let mut additional = if bytes[5] == SUPPLEMENT_VERSION {
                crate::supplement_wire::decode(&bytes[end..])?
            } else {
                options
                    .deserialize::<OldSupplement>(&bytes[end..])
                    .map_err(|e| Error::Corrupt(e.to_string()))?
                    .logical()?
            };
            merge_legacy_count(&mut additional, legacy.moves)?;
            if (flags != 0)
                == additional
                    .details
                    .as_ref()
                    .is_none_or(|d| d.undecodable_text.is_empty())
            {
                return Err(Error::Corrupt("facts text flag mismatch".into()));
            }
            return Ok(Self::Supplemented(Box::new((legacy, additional))));
        }
        let a: ExtendedAttributes = match bytes.get(5) {
            Some(&EXTENDED_VERSION) => options
                .deserialize(&bytes[6..])
                .map_err(|e| Error::Corrupt(e.to_string()))?,
            Some(&LEGACY_EXTENDED_VERSION) => options
                .deserialize::<OldExtended>(&bytes[6..])
                .map_err(|e| Error::Corrupt(e.to_string()))?
                .logical()?,
            _ => return Err(Error::Unsupported("record facts wire version")),
        };
        if a.attributes.kind != kind {
            return Err(Error::Corrupt("record facts kind mismatch".into()));
        }
        Ok(Self::Extended(Box::new(a)))
    }
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        let bytes = match self {
            Self::Legacy(a) => bincode::serialize(a),
            Self::Supplemented(a) => {
                let mut bytes =
                    bincode::serialize(&a.0.kind).map_err(|e| Error::Invalid(e.to_string()))?;
                bytes.extend([
                    EXTENDED_TAG,
                    SUPPLEMENT_VERSION,
                    u8::from(
                        a.1.details
                            .as_ref()
                            .is_some_and(|d| !d.undecodable_text.is_empty()),
                    ),
                ]);
                let len =
                    bincode::serialized_size(&a.0).map_err(|e| Error::Invalid(e.to_string()))?;
                let len = u32::try_from(len).map_err(|_| Error::ResourceLimit)?;
                bytes.extend(len.to_le_bytes());
                bincode::serialize_into(&mut bytes, &a.0)
                    .map_err(|e| Error::Invalid(e.to_string()))?;
                crate::supplement_wire::encode(&mut bytes, &a.1)?;
                Ok(bytes)
            }

            Self::Extended(a) => {
                let mut bytes = bincode::serialize(&a.attributes.kind)
                    .map_err(|e| Error::Invalid(e.to_string()))?;
                bytes.extend([EXTENDED_TAG, EXTENDED_VERSION]);
                bincode::serialize_into(&mut bytes, a.as_ref()).map(|()| bytes)
            }
        }
        .map_err(|e| Error::Invalid(e.to_string()))?;
        if bytes.len() > MAX_FACTS {
            return Err(Error::ResourceLimit);
        }
        Ok(bytes)
    }
    pub fn is_extended(&self) -> bool {
        !matches!(self, Self::Legacy(_))
    }
    pub fn kind(&self) -> RecordKind {
        match self {
            Self::Legacy(a) => a.kind,
            Self::Supplemented(a) => a.0.kind,
            Self::Extended(a) => a.attributes.kind,
        }
    }
    pub fn result(&self) -> Fact<Score> {
        match self {
            Self::Legacy(a) => a.result(),
            Self::Supplemented(a) => a.0.result(),
            Self::Extended(a) => a.result,
        }
    }
    pub fn eco(&self) -> Fact<EcoCode> {
        match self {
            Self::Legacy(a) => eco_fact(a.kind, a.eco, a.native_eco_code),
            Self::Supplemented(a) => eco_fact(a.0.kind, a.0.eco, a.0.native_eco_code),
            Self::Extended(a) => a.attributes.eco,
        }
    }
    pub fn time_controls(&self) -> Fact<TimeControls> {
        match self {
            Self::Legacy(a) => time_fact(a.time_control_flags),
            Self::Supplemented(a) => time_fact(a.0.time_control_flags),
            Self::Extended(a) => a.attributes.time_controls,
        }
    }
    pub fn reported_count(&self, unit: CountUnit) -> Fact<ReportedCount> {
        if let Some(a) = self.additional() {
            return a.count(unit);
        }
        match (self, unit) {
            (Self::Legacy(a), CountUnit::FullMoves) => a.moves.map_or(Fact::Unsupported, |value| {
                Fact::Value(ReportedCount {
                    value,
                    unit,
                    precision: CountPrecision::Unspecified,
                })
            }),
            _ => Fact::Unsupported,
        }
    }
    pub fn additional(&self) -> Option<&AdditionalMetadata> {
        match self {
            Self::Legacy(_) => None,
            Self::Supplemented(a) => Some(&a.1),
            Self::Extended(a) => a.attributes.additional.as_deref(),
        }
    }
    pub fn uncertain_text(&self) -> bool {
        self.additional()
            .and_then(|a| a.details.as_ref())
            .is_some_and(|d| !d.undecodable_text.is_empty())
    }
    pub fn text_is_undecodable(&self, field: chessdb::metadata::TextField) -> bool {
        self.additional()
            .and_then(|a| a.details.as_ref())
            .is_some_and(|d| d.undecodable_text.contains(&field))
    }
    pub fn text(&self, field: chessdb::metadata::TextField) -> Option<&str> {
        use chessdb::metadata::TextField as F;
        let (names, annotator, source) = match self {
            Self::Legacy(a) => (&a.names, &a.annotator, &a.source),
            Self::Supplemented(a) => (&a.0.names, &a.0.annotator, &a.0.source),
            Self::Extended(a) => (
                &a.attributes.names,
                &a.attributes.annotator,
                &a.attributes.source,
            ),
        };
        match field {
            F::Annotator => annotator.as_deref(),
            F::Source => source.as_deref(),
            F::WhiteLastName => names[0].last.as_deref(),
            F::WhiteFirstName => names[0].first.as_deref(),
            F::BlackLastName => names[1].last.as_deref(),
            F::BlackFirstName => names[1].first.as_deref(),
            _ => None,
        }
    }
    pub fn into_logical(self) -> Result<RecordAttributes, Error> {
        match self {
            Self::Legacy(a) => a.into_logical(),
            Self::Supplemented(a) => {
                let (legacy, extra) = *a;
                legacy.into_logical_with(Some(Box::new(extra)))
            }
            Self::Extended(a) => Ok(a.attributes),
        }
    }
    pub fn validate_playable(&self, g: &Game) -> Result<(), Error> {
        match self {
            Self::Legacy(a) => a.validate_playable(g),
            Self::Supplemented(a) => {
                a.0.validate_playable(g)?;
                if !a.1.valid_for_record(g.header.result) {
                    return Err(Error::Invalid("invalid supplementary metadata".into()));
                }
                Ok(())
            }

            Self::Extended(a) => {
                if a.result != g.header.result {
                    return Err(Error::Invalid("stored record score mismatch".into()));
                }
                a.attributes.validate_playable(g)
            }
        }
    }
    pub fn facts(&self, h: Header) -> Result<RecordFacts, Error> {
        match self {
            Self::Legacy(a) => Ok(a.facts(h)),
            Self::Supplemented(a)
                if a.1
                    .details
                    .as_ref()
                    .is_none_or(|d| d.undecodable_text.is_empty()) =>
            {
                Ok(a.0.facts(h))
            }
            _ => Err(Error::Unsupported(
                "legacy research metadata projection of extended record",
            )),
        }
    }
}
/// Distinct idempotency tags prevent collisions between legacy and extended
/// serialization. Existing representable requests keep their exact digest.
pub(crate) fn hash_record(
    writer: &mut impl std::io::Write,
    tag: u8,
    r: &chessdb::record::records::PlayableRecord,
) -> Result<(), Error> {
    match wire_ref(&r.attributes, r.game.header.result) {
        Ok(w) => {
            writer
                .write_all(&[tag])
                .map_err(|e| Error::Io(e.to_string()))?;
            bincode::serialize_into(writer, &(crate::legacy_header::wire_game(&r.game), w))
        }
        Err(Error::Unsupported(_)) => {
            writer
                .write_all(&[tag + 3])
                .map_err(|e| Error::Io(e.to_string()))?;
            bincode::serialize_into(writer, r)
        }
        Err(e) => return Err(e),
    }
    .map_err(|e| Error::Invalid(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_wire_and_canonical_projection_are_byte_identical() {
        let bytes = include_bytes!("testdata/facts.bin");
        let legacy: LegacyAttributes = bincode::deserialize(bytes).unwrap();
        assert_eq!(bincode::serialize(&legacy).unwrap(), bytes);
        let result = legacy.result();
        let a = legacy.into_logical().unwrap();
        assert_eq!(result, Fact::Value(Score::BothLost));
        assert_eq!(
            a.eco,
            Fact::Value(EcoCode {
                code: 120,
                extension: Some(EcoExtension {
                    scheme: EcoScheme::ChessBase,
                    subdivision: 3
                })
            })
        );
        assert_eq!(a.time_controls, Fact::Value(stored_time_controls(0x60)));
        assert_eq!(
            a.provenance.as_ref().unwrap().source_record(),
            Some(GameId(0))
        );
        assert_eq!(
            bincode::serialize(&wire_ref(&a, result).unwrap()).unwrap(),
            bytes
        );
        assert_eq!(
            bincode::serialize(&LegacyAttributes::from_logical(a, result).unwrap()).unwrap(),
            bytes
        );
    }
    #[test]
    fn legacy_eco_columns_roundtrip_independently() {
        let original: LegacyAttributes =
            bincode::deserialize(include_bytes!("testdata/facts.bin")).unwrap();
        for kind in [RecordKind::Game, RecordKind::Analysis] {
            for raw in [None, Some(0), Some(129), Some(64128), Some(64576)] {
                for tuple in [None, Some((0, 1)), Some((120, 3))] {
                    let mut old = original.clone();
                    old.kind = kind;
                    old.native_eco_code = raw;
                    old.eco = tuple;
                    let expected = bincode::serialize(&old).unwrap();
                    let result = old.result();
                    let logical = old.into_logical().unwrap();
                    let actual = bincode::serialize(&wire_ref(&logical, result).unwrap()).unwrap();
                    assert_eq!(actual, expected);
                }
            }
        }
    }
    #[test]
    fn unsupported_source_evidence_is_not_silently_discarded() {
        let legacy: LegacyAttributes =
            bincode::deserialize(include_bytes!("testdata/facts.bin")).unwrap();
        let mut a = legacy.into_logical().unwrap();
        a.provenance = Some(
            SourceProvenance::new("org.example.driver", "metadata", 1, None, &[1, 2, 3]).unwrap(),
        );
        assert!(matches!(
            wire_ref(&a, Fact::Value(Score::BothLost)),
            Err(Error::Unsupported(_))
        ));
    }
}

#[cfg(test)]
mod historical_extended_tests {
    use super::*;
    #[test]
    fn legacy_extended_row_projects_and_reencodes_without_losing_facts() {
        use chessdb::metadata::{
            AwardMethod, Rating, RatingCategory, RatingKind, RatingSystem, TextField,
        };
        let kind = RatingKind {
            system: RatingSystem::Uscf,
            category: RatingCategory::Unspecified,
        };
        let source =
            SourceProvenance::new("org.example", "source", 1, Some(GameId(9)), &[1, 2, 3]).unwrap();
        let old = OldExtended {
            result: Fact::Value(Score::WhiteWin),
            attributes: OldAttributes {
                kind: RecordKind::Game,
                names: Default::default(),
                author: None,
                annotator: Some("test".into()),
                source: None,
                eco: Fact::Missing,
                chess960: false,
                moves: Some(17),
                round: Some(3),
                subround: None,
                time_controls: Fact::Missing,
                provenance: Some(source.clone()),
                additional: Some(Box::new(OldSupplement {
                    event_date: Fact::Missing,
                    award_method: Fact::Value(AwardMethod::NonForfeit),
                    ratings: [
                        vec![Rating {
                            kind,
                            value: Fact::Value(70_000),
                        }],
                        vec![],
                    ],
                    counts: [Fact::Unsupported; 2],
                    provenance: vec![source],
                    undecodable_text: vec![TextField::White],
                })),
            },
        };
        let mut bytes = bincode::serialize(&RecordKind::Game).unwrap();
        bytes.extend([EXTENDED_TAG, LEGACY_EXTENDED_VERSION]);
        bincode::serialize_into(&mut bytes, &old).unwrap();
        let migrated = StoredAttributes::decode(&bytes).unwrap();
        assert_eq!(
            migrated.reported_count(CountUnit::FullMoves),
            Fact::Value(ReportedCount {
                value: 17,
                unit: CountUnit::FullMoves,
                precision: CountPrecision::Unspecified,
            })
        );
        assert_eq!(
            migrated
                .additional()
                .unwrap()
                .rating(chessdb::metadata::PlayerSide::White, kind),
            Fact::Value(70_000)
        );
        assert!(migrated.text_is_undecodable(TextField::White));
        let encoded = migrated.encode().unwrap();
        assert_eq!(encoded[5], EXTENDED_VERSION);
        assert_eq!(StoredAttributes::decode(&encoded).unwrap(), migrated);
        for i in 0..bytes.len() {
            assert!(StoredAttributes::decode(&bytes[..i]).is_err());
        }
    }
}
