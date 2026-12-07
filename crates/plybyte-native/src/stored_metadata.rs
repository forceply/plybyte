//! Private P0LAB record-facts wire codec. The legacy field order, enum
//! ordinals and kind prefix remain unchanged. The public logical metadata
//! contract does not contain these format-specific fields.
use chessdb::{
    metadata::{
        EcoCode, EcoExtension, EcoScheme, Fact, ProvenanceSchema, Score, SourceProvenance,
        TimeControls,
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
pub(crate) type StoredAttributes = Wire<[NameParts; 2], Option<String>, Option<NameParts>>;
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
    if a.additional.is_some()
        || a.provenance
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
        moves: a.moves,
        round: a.round,
        subround: a.subround,
        time_control_flags: p.flags,
    })
}
impl StoredAttributes {
    pub fn from_logical(a: RecordAttributes, result: Fact<Score>) -> Result<Self, Error> {
        let w = wire_ref(&a, result)?;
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
            moves: self.moves,
            round: self.round,
            subround: self.subround,
            time_controls,
            provenance,
            additional: None,
        })
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_wire_and_canonical_projection_are_byte_identical() {
        let bytes = include_bytes!("testdata/facts.bin");
        let legacy: StoredAttributes = bincode::deserialize(bytes).unwrap();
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
            bincode::serialize(&StoredAttributes::from_logical(a, result).unwrap()).unwrap(),
            bytes
        );
    }
    #[test]
    fn legacy_eco_columns_roundtrip_independently() {
        let original: StoredAttributes =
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
        let legacy: StoredAttributes =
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
