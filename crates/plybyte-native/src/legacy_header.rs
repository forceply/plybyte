//! Private physical result projection; not a public compatibility type.
use plybyte_core::{Entity, Fact, Game, GameId, Header, Line, PartialDate, Score, Start};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum LegacyResult {
    WhiteWin,
    BlackWin,
    Draw,
    Unfinished,
    Unknown,
}
impl LegacyResult {
    pub(crate) fn of(r: Fact<Score>) -> Self {
        match r {
            Fact::Value(Score::WhiteWin) => Self::WhiteWin,
            Fact::Value(Score::BlackWin) => Self::BlackWin,
            Fact::Value(Score::Draw) => Self::Draw,
            Fact::Value(Score::Unfinished) => Self::Unfinished,
            _ => Self::Unknown,
        }
    }
    pub(crate) fn fact(self) -> Fact<Score> {
        match self {
            Self::WhiteWin => Fact::Value(Score::WhiteWin),
            Self::BlackWin => Fact::Value(Score::BlackWin),
            Self::Draw => Fact::Value(Score::Draw),
            Self::Unfinished => Fact::Value(Score::Unfinished),
            Self::Unknown => Fact::Missing,
        }
    }
}
/// Private scalar codec: common Missing/u16 values retain the old Option
/// bytes. Exceptional facts use explicit extension tags, never truncation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RatingWire(pub Fact<u32>);
impl Serialize for RatingWire {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeTuple;
        match self.0 {
            Fact::Missing => serializer.serialize_u8(0),
            Fact::Undecodable => serializer.serialize_u8(2),
            Fact::Unsupported => serializer.serialize_u8(3),
            Fact::Value(n) => {
                let mut tuple = serializer.serialize_tuple(2)?;
                if let Ok(n) = u16::try_from(n) {
                    tuple.serialize_element(&1u8)?;
                    tuple.serialize_element(&n)?;
                } else {
                    tuple.serialize_element(&4u8)?;
                    tuple.serialize_element(&n)?;
                }
                tuple.end()
            }
        }
    }
}
impl<'de> Deserialize<'de> for RatingWire {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        struct RatingVisitor;
        impl<'de> serde::de::Visitor<'de> for RatingVisitor {
            type Value = RatingWire;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a native rating tag and optional value")
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut a: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                use serde::de::Error;
                let missing = || Error::custom("truncated rating");
                Ok(RatingWire(
                    match a.next_element::<u8>()?.ok_or_else(missing)? {
                        0 => Fact::Missing,
                        1 => Fact::Value(u32::from(a.next_element::<u16>()?.ok_or_else(missing)?)),
                        2 => Fact::Undecodable,
                        3 => Fact::Unsupported,
                        4 => {
                            let n = a.next_element::<u32>()?.ok_or_else(missing)?;
                            if n <= u32::from(u16::MAX) {
                                return Err(Error::custom("noncanonical wide rating"));
                            }
                            Fact::Value(n)
                        }
                        _ => return Err(Error::custom("invalid rating tag")),
                    },
                ))
            }
        }
        deserializer.deserialize_tuple(2, RatingVisitor)
    }
}
pub(crate) fn known_rating(f: Fact<u32>) -> Option<u32> {
    match f {
        Fact::Value(n) if n > 0 => Some(n),
        _ => None,
    }
}
#[derive(Serialize, Deserialize)]
pub(crate) struct HeaderWire<E, S, T> {
    id: GameId,
    white: E,
    black: E,
    event: E,
    site: E,
    date: PartialDate,
    white_elo: RatingWire,
    black_elo: RatingWire,
    result: LegacyResult,
    eco: S,
    round: S,
    tags: T,
    mainline_plies: u32,
}
pub(crate) type OwnedHeader = HeaderWire<Entity, Option<String>, BTreeMap<String, String>>;
type HeaderRef<'a> = HeaderWire<&'a Entity, &'a Option<String>, &'a BTreeMap<String, String>>;
pub(crate) fn wire_header(h: &Header) -> HeaderRef<'_> {
    HeaderWire {
        id: h.id,
        white: &h.white,
        black: &h.black,
        event: &h.event,
        site: &h.site,
        date: h.date,
        white_elo: RatingWire(h.white_elo),
        black_elo: RatingWire(h.black_elo),
        result: LegacyResult::of(h.result),
        eco: &h.eco,
        round: &h.round,
        tags: &h.tags,
        mainline_plies: h.mainline_plies,
    }
}
impl OwnedHeader {
    pub(crate) fn logical(self) -> Header {
        Header {
            id: self.id,
            white: self.white,
            black: self.black,
            event: self.event,
            site: self.site,
            date: self.date,
            white_elo: self.white_elo.0,
            black_elo: self.black_elo.0,
            result: self.result.fact(),
            eco: self.eco,
            round: self.round,
            tags: self.tags,
            mainline_plies: self.mainline_plies,
        }
    }
}
pub(crate) fn wire_game(g: &Game) -> (HeaderRef<'_>, &Start, &Line) {
    (wire_header(&g.header), &g.start, &g.line)
}
#[cfg(test)]
pub(crate) type LegacyGame = (OwnedHeader, Start, Line);

#[cfg(test)]
mod rating_wire_tests {
    use super::*;
    use bincode::Options;

    #[test]
    fn old_rating_bytes_and_full_width_facts() {
        for n in [
            None,
            Some(0u16),
            Some(1),
            Some(250),
            Some(251),
            Some(2400),
            Some(u16::MAX),
        ] {
            let fact = n.map_or(Fact::Missing, |n| Fact::Value(u32::from(n)));
            let wire = RatingWire(fact);
            assert_eq!(
                bincode::serialize(&n).unwrap(),
                bincode::serialize(&wire).unwrap()
            );
            let old = bincode::DefaultOptions::new()
                .with_varint_encoding()
                .serialize(&n)
                .unwrap();
            let new = bincode::DefaultOptions::new()
                .with_varint_encoding()
                .serialize(&wire)
                .unwrap();
            assert_eq!(old, new);
            assert_eq!(
                bincode::deserialize::<RatingWire>(&bincode::serialize(&wire).unwrap()).unwrap(),
                wire
            );
        }
        for fact in [
            Fact::Missing,
            Fact::Undecodable,
            Fact::Unsupported,
            Fact::Value(65536),
            Fact::Value(u32::MAX),
        ] {
            let record = (RatingWire(fact), 17u32, RatingWire(fact), 19u8);
            let bytes = bincode::serialize(&record).unwrap();
            assert_eq!(
                bincode::deserialize::<(RatingWire, u32, RatingWire, u8)>(&bytes).unwrap(),
                record
            );
            for n in 0..bytes.len() {
                assert!(
                    bincode::deserialize::<(RatingWire, u32, RatingWire, u8)>(&bytes[..n]).is_err()
                );
            }
        }
    }
}
