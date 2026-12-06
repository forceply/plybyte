//! Versioned, bounded encoding of a native cursor's exact binding.
//! This is not a query parser, database format, or authentication token.
use super::*;

const MAGIC: &[u8; 8] = b"CDBCUR01";
const HEADER: usize = 57;
/// Maximum encoded cursor size, including the exact query binding.
pub const CURSOR_WIRE_MAX_BYTES: usize = 256 * 1024;

#[derive(Default)]
struct Encoder(Vec<u8>);
impl Encoder {
    fn put(&mut self, bytes: &[u8]) -> Result<()> {
        if self
            .0
            .len()
            .checked_add(bytes.len())
            .is_none_or(|n| n > CURSOR_WIRE_MAX_BYTES)
        {
            return Err(QueryError::ResourceLimit);
        }
        self.0
            .try_reserve(bytes.len())
            .map_err(|_| QueryError::ResourceLimit)?;
        self.0.extend_from_slice(bytes);
        Ok(())
    }
    fn byte(&mut self, value: u8) -> Result<()> {
        self.put(&[value])
    }
    fn flag(&mut self, value: bool) -> Result<()> {
        self.byte(u8::from(value))
    }
    fn u16(&mut self, value: u16) -> Result<()> {
        self.put(&value.to_le_bytes())
    }
    fn u32(&mut self, value: u32) -> Result<()> {
        self.put(&value.to_le_bytes())
    }
    fn u64(&mut self, value: u64) -> Result<()> {
        self.put(&value.to_le_bytes())
    }
    fn len(&mut self, n: usize) -> Result<()> {
        self.u32(u32::try_from(n).map_err(|_| QueryError::ResourceLimit)?)
    }
    fn option<T>(
        &mut self,
        value: Option<T>,
        write: impl FnOnce(&mut Self, T) -> Result<()>,
    ) -> Result<()> {
        match value {
            None => self.byte(0),
            Some(v) => {
                self.byte(1)?;
                write(self, v)
            }
        }
    }
    fn color(&mut self, c: Color) -> Result<()> {
        self.flag(c == Color::Black)
    }
    fn role(&mut self, role: Role) -> Result<()> {
        self.byte(match role {
            Role::Pawn => 0,
            Role::Knight => 1,
            Role::Bishop => 2,
            Role::Rook => 3,
            Role::Queen => 4,
            Role::King => 5,
        })
    }
    fn text_field(&mut self, f: TextField) -> Result<()> {
        self.byte(match f {
            TextField::White => 0,
            TextField::Black => 1,
            TextField::Event => 2,
            TextField::Site => 3,
            TextField::Eco => 4,
            TextField::Round => 5,
            TextField::Annotator => 6,
            TextField::Source => 7,
        })
    }
    fn number_field(&mut self, f: NumberField) -> Result<()> {
        self.byte(match f {
            NumberField::Year => 0,
            NumberField::WhiteElo => 1,
            NumberField::BlackElo => 2,
            NumberField::MainlinePlies => 3,
        })
    }
    fn field(&mut self, f: Field) -> Result<()> {
        match f {
            Field::Text(t) => {
                self.byte(0)?;
                self.text_field(t)
            }
            Field::Number(n) => {
                self.byte(1)?;
                self.number_field(n)
            }
            Field::Date => self.byte(2),
            Field::Score => self.byte(3),
            Field::TimeControl => self.byte(4),
        }
    }
    fn date(&mut self, d: PartialDate) -> Result<()> {
        let PartialDate { year, month, day } = d;
        self.u16(year)?;
        self.option(month, Self::byte)?;
        self.option(day, Self::byte)
    }
    fn metadata(&mut self, atom: &MetadataAtom) -> Result<()> {
        match atom {
            MetadataAtom::Text { field, mode, value } => {
                self.byte(0)?;
                self.text_field(*field)?;
                self.byte(match mode {
                    TextMatch::Prefix => 0,
                    TextMatch::Contains => 1,
                    TextMatch::Exact => 2,
                })?;
                self.len(value.len())?;
                self.put(value.as_bytes())
            }
            MetadataAtom::Number { field, min, max } => {
                self.byte(1)?;
                self.number_field(*field)?;
                self.option(*min, Self::u32)?;
                self.option(*max, Self::u32)
            }
            MetadataAtom::Date(DateRange { from, to }) => {
                self.byte(2)?;
                self.option(*from, Self::date)?;
                self.option(*to, Self::date)
            }
            MetadataAtom::Score(s) => {
                self.byte(3)?;
                self.byte(match s {
                    Score::WhiteWin => 0,
                    Score::BlackWin => 1,
                    Score::Draw => 2,
                    Score::BothLost => 3,
                    Score::Unfinished => 4,
                })
            }
            MetadataAtom::TimeControl(t) => {
                self.byte(4)?;
                self.byte(match t {
                    TimeControl::Classical => 0,
                    TimeControl::Rapid => 1,
                    TimeControl::Blitz => 2,
                    TimeControl::Correspondence => 3,
                })
            }
            MetadataAtom::Missing(f) => {
                self.byte(5)?;
                self.field(*f)
            }
            MetadataAtom::Present(f) => {
                self.byte(6)?;
                self.field(*f)
            }
        }
    }
    fn fragment(&mut self, fragment: &Fragment) -> Result<()> {
        let Fragment { men } = fragment;
        self.len(men.len())?;
        for (sq, man) in men {
            self.byte(*sq)?;
            match man {
                crate::Man::Piece(c, r) => {
                    self.byte(0)?;
                    self.color(*c)?;
                    self.role(*r)?;
                }
                crate::Man::Any(c) => {
                    self.byte(1)?;
                    self.color(*c)?;
                }
            }
        }
        Ok(())
    }
    fn count(&mut self, c: Count) -> Result<()> {
        let Count { min, max } = c;
        self.put(&[min as u8, max as u8])
    }
    fn side(&mut self, side: &SideMaterial) -> Result<()> {
        let SideMaterial {
            queens,
            rooks,
            bishops,
            knights,
            pawns,
            minors,
            total,
            pawn_flags,
        } = side;
        for n in [queens, rooks, bishops, knights, pawns, minors, total] {
            self.option(*n, Self::count)?;
        }
        let PawnFlags {
            doubled,
            passed,
            connected,
            isolated,
            backward,
        } = pawn_flags;
        for f in [doubled, passed, connected, isolated, backward] {
            self.byte(match f {
                None => 0,
                Some(false) => 1,
                Some(true) => 2,
            })?;
        }
        Ok(())
    }
    fn material(&mut self, m: &MaterialCondition) -> Result<()> {
        let MaterialCondition {
            white,
            black,
            ignore_colours,
            difference,
            total,
            tablebases,
            opposite_bishops,
            even_bishops,
            good_bishop,
            bad_bishop,
            blocked,
            not_blocked,
            symmetric,
            not_symmetric,
            both_wings,
            one_wing,
        } = m;
        self.side(white)?;
        self.side(black)?;
        for f in [
            ignore_colours,
            difference,
            total,
            tablebases,
            opposite_bishops,
            even_bishops,
            good_bishop,
            bad_bishop,
            blocked,
            not_blocked,
            symmetric,
            not_symmetric,
            both_wings,
            one_wing,
        ] {
            self.flag(*f)?;
        }
        Ok(())
    }
    fn board(&mut self, atom: &BoardAtom) -> Result<()> {
        match atom {
            BoardAtom::Exact(p) => {
                self.byte(0)?;
                self.put(&p.key())
            }
            BoardAtom::Material(m) => {
                self.byte(1)?;
                self.material(m)
            }
            BoardAtom::Fragment(FragmentCondition {
                look_for,
                alternatives,
                exclude,
                mirror_horizontal,
                mirror_vertical,
            }) => {
                self.byte(2)?;
                self.fragment(look_for)?;
                self.fragment(alternatives)?;
                self.fragment(exclude)?;
                self.flag(*mirror_horizontal)?;
                self.flag(*mirror_vertical)
            }
            BoardAtom::RoleCount {
                color,
                role,
                min,
                max,
            } => {
                self.byte(3)?;
                self.color(*color)?;
                self.role(*role)?;
                self.byte(*min)?;
                self.byte(*max)
            }
            BoardAtom::PawnMask { color, mask } => {
                self.byte(4)?;
                self.color(*color)?;
                self.u64(*mask)
            }
        }
    }
    fn expr<A>(&mut self, e: &Expr<A>, leaf: fn(&mut Self, &A) -> Result<()>) -> Result<()> {
        match e {
            Expr::True => self.byte(0),
            Expr::False => self.byte(1),
            Expr::Atom(a) => {
                self.byte(2)?;
                leaf(self, a)
            }
            Expr::All(v) | Expr::Any(v) => {
                self.byte(if matches!(e, Expr::All(_)) { 3 } else { 4 })?;
                self.len(v.len())?;
                for child in v {
                    self.expr(child, leaf)?;
                }
                Ok(())
            }
            Expr::Not(x) => {
                self.byte(5)?;
                self.expr(x, leaf)
            }
        }
    }
    fn record(&mut self, atom: &RecordAtom) -> Result<()> {
        match atom {
            RecordAtom::Annotation(a) => {
                use crate::annotation::{Criterion, Kind, Scope};
                self.byte(3)?;
                self.byte(match a.scope {
                    Scope::Any => 0,
                    Scope::Record => 1,
                    Scope::Initial => 2,
                    Scope::MainlineMove => 3,
                    Scope::VariationMove => 4,
                })?;
                match &a.criterion {
                    Criterion::Any => self.byte(0),
                    Criterion::Kind(k) => {
                        self.byte(1)?;
                        self.byte(match k {
                            Kind::Text => 0,
                            Kind::Symbol => 1,
                            Kind::ColoredSquare => 2,
                            Kind::ColoredArrow => 3,
                            Kind::Training => 4,
                            Kind::Multimedia => 5,
                            Kind::PawnStructure => 6,
                            Kind::PiecePath => 7,
                            Kind::CriticalPosition => 8,
                            Kind::Medal => 9,
                            Kind::Clock => 10,
                            Kind::Evaluation => 11,
                        })
                    }
                    Criterion::Text { value, mode } => {
                        self.byte(2)?;
                        self.byte(match mode {
                            TextMatch::Prefix => 0,
                            TextMatch::Contains => 1,
                            TextMatch::Exact => 2,
                        })?;
                        self.len(value.len())?;
                        self.put(value.as_bytes())
                    }
                    Criterion::WholeWord(value) => {
                        self.byte(4)?;
                        self.len(value.len())?;
                        self.put(value.as_bytes())
                    }
                    Criterion::Symbol(n) => {
                        self.byte(3)?;
                        self.u16(*n)
                    }
                }
            }
            RecordAtom::Metadata(m) => {
                self.byte(0)?;
                self.metadata(m)
            }
            RecordAtom::Exists(PositionSearch { expression, window }) => {
                self.byte(1)?;
                let Window {
                    first,
                    last,
                    length,
                    numbering,
                    scope,
                } = window;
                self.u16(*first)?;
                self.u16(*last)?;
                self.u16(*length)?;
                self.byte(match numbering {
                    MoveNumbering::Fen => 0,
                    MoveNumbering::Relative => 1,
                })?;
                self.byte(match scope {
                    VariationScope::Mainline => 0,
                    VariationScope::AllVariations => 1,
                })?;
                self.expr(expression, Self::board)
            }
            RecordAtom::Terminal(e) => {
                use crate::metadata::Ending;
                self.byte(2)?;
                self.byte(match e {
                    Ending::Mate => 0,
                    Ending::Stalemate => 1,
                    Ending::Check => 2,
                    Ending::Other => 3,
                })
            }
        }
    }
    fn binding(&mut self, query: &Query, opening: Option<&ExactPosition>) -> Result<()> {
        query.validate()?;
        self.option(opening, |e, p| e.put(&p.key()))?;
        let Query {
            expression,
            eligibility,
            sort,
            projection,
            annotation_inventory,
        } = query;
        self.byte(match eligibility {
            Eligibility::Games => 0,
            Eligibility::Analysis => 1,
            Eligibility::GamesAndAnalysis => 2,
            Eligibility::GuidingTexts => 3,
        })?;
        self.byte(match sort {
            Sort::Id => 0,
            Sort::YearAscending => 1,
            Sort::YearDescending => 2,
            Sort::WhiteEloDescending => 3,
            Sort::BlackEloDescending => 4,
            Sort::StrongestDescending => 5,
            Sort::DateAscending => 6,
            Sort::DateDescending => 7,
        })?;
        self.byte(match projection {
            Projection::Ids => 0,
            Projection::FirstWitnessPerClause => 1,
            Projection::AllWitnesses => 2,
        })?;
        self.expr(expression, Self::record)?;
        // Optional trailing requirement keeps previous unqualified cursor
        // bindings byte-identical. Explicit bindings cannot be reused for
        // an implicit or different inventory.
        if let Some(inventory) = annotation_inventory {
            self.byte(match inventory {
                crate::annotation::Inventory::StoredLogical => 1,
                crate::annotation::Inventory::NativeSource => 2,
                crate::annotation::Inventory::Unspecified => {
                    return Err(QueryError::Invalid("annotation inventory requirement"));
                }
            })?;
        }
        Ok(())
    }
}

impl Cursor {
    /// Snapshot identity of a cursor already produced or validated by a native reader.
    pub fn snapshot(&self) -> Snapshot {
        self.snapshot
    }
    /// Encode the exact structural query, sort, target, snapshot and rank boundary.
    /// The v1 token is bounded and portable between matching experimental contracts.
    /// It contains query text and is not a MAC or encrypted transport credential.
    pub fn encode(&self) -> Result<Vec<u8>> {
        let mut e = Encoder::default();
        e.put(MAGIC)?;
        e.put(&self.snapshot.source)?;
        e.u64(self.snapshot.generation)?;
        e.flag(self.after.missing)?;
        e.u64(self.after.value)?;
        e.u64(self.after.tie)?;
        e.u64(self.after.id.0)?;
        e.binding(&self.query, self.opening.as_ref())?;
        Ok(e.0)
    }
    /// Decode against the expected live snapshot, typed query and optional
    /// explorer target. No caller-supplied query is reconstructed from bytes.
    /// Native execution checks the binding again; applications exposing tokens
    /// to untrusted clients must separately authenticate them.
    pub fn decode(
        bytes: &[u8],
        snapshot: Snapshot,
        query: &Query,
        opening: Option<&ExactPosition>,
    ) -> Result<Self> {
        if bytes.len() > CURSOR_WIRE_MAX_BYTES {
            return Err(QueryError::ResourceLimit);
        }
        if bytes.len() < HEADER {
            return Err(QueryError::Invalid("truncated cursor"));
        }
        if &bytes[..8] != MAGIC {
            return Err(if &bytes[..6] == b"CDBCUR" {
                QueryError::Unsupported("cursor wire version")
            } else {
                QueryError::Invalid("cursor magic")
            });
        }
        let u64_at = |offset| {
            u64::from_le_bytes(
                bytes[offset..offset + 8]
                    .try_into()
                    .expect("validated header"),
            )
        };
        if bytes[8..24] != snapshot.source || u64_at(24) != snapshot.generation {
            return Err(QueryError::StaleCursor);
        }
        let missing = match bytes[32] {
            0 => false,
            1 => true,
            _ => return Err(QueryError::Invalid("cursor missing flag")),
        };
        let after = SortKey {
            missing,
            value: u64_at(33),
            tie: u64_at(41),
            id: GameId(u64_at(49)),
        };
        let mut expected = Encoder::default();
        expected.binding(query, opening)?;
        if bytes[HEADER..] != expected.0 {
            return Err(QueryError::CursorQueryMismatch);
        }
        if after.id.0 == 0
            || (after.missing && after.value != 0)
            || (query.sort == Sort::Id && (after.missing || after.value != 0 || after.tie != 0))
        {
            return Err(QueryError::Invalid("cursor rank boundary"));
        }
        Ok(Self {
            snapshot,
            query: query.clone(),
            opening: opening.cloned(),
            after,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn portable_cursor_exact_binding_and_bounded_errors() {
        let snapshot = Snapshot {
            source: [7; 16],
            generation: 42,
        };
        let target = ExactPosition::from_board(&Board::startpos());
        let query = Query::new(
            Expr::atom(RecordAtom::Metadata(MetadataAtom::Text {
                field: TextField::Event,
                mode: TextMatch::Contains,
                value: "Zürich".into(),
            }))
            .and(Expr::atom(RecordAtom::Exists(
                PositionSearch::new(
                    Expr::atom(BoardAtom::Material(MaterialCondition {
                        white: SideMaterial {
                            pawns: Some(Count::exactly(8)),
                            ..Default::default()
                        },
                        ..Default::default()
                    }))
                    .or(Expr::atom(BoardAtom::Exact(target.clone()))),
                    Window::new(1, 40, 2, MoveNumbering::Relative, VariationScope::Mainline)
                        .unwrap(),
                )
                .unwrap(),
            ))),
        );
        let c = Cursor {
            snapshot,
            query: query.clone(),
            opening: None,
            after: SortKey {
                missing: false,
                value: 0,
                tie: 0,
                id: GameId(5),
            },
        };
        let bytes = c.encode().unwrap();
        assert_eq!(Cursor::decode(&bytes, snapshot, &query, None).unwrap(), c);
        assert_eq!(
            Cursor::decode(
                &bytes,
                Snapshot {
                    generation: 43,
                    ..snapshot
                },
                &query,
                None
            ),
            Err(QueryError::StaleCursor)
        );
        assert_eq!(
            Cursor::decode(
                &bytes,
                snapshot,
                &query.clone().with_sort(Sort::DateDescending),
                None
            ),
            Err(QueryError::CursorQueryMismatch)
        );
        assert_eq!(
            Cursor::decode(&bytes, snapshot, &query, Some(&target)),
            Err(QueryError::CursorQueryMismatch)
        );
        assert!(Cursor::decode(&bytes[..HEADER - 1], snapshot, &query, None).is_err());
        let mut malformed = bytes.clone();
        malformed[32] = 2;
        assert!(matches!(
            Cursor::decode(&malformed, snapshot, &query, None),
            Err(QueryError::Invalid(_))
        ));
        malformed = bytes.clone();
        malformed[7] = b'2';
        assert!(matches!(
            Cursor::decode(&malformed, snapshot, &query, None),
            Err(QueryError::Unsupported(_))
        ));
        assert_eq!(
            Cursor::decode(&vec![0; CURSOR_WIRE_MAX_BYTES + 1], snapshot, &query, None),
            Err(QueryError::ResourceLimit)
        );
        let root = Cursor {
            query: Query::new(Expr::True),
            opening: Some(target.clone()),
            ..c
        };
        let encoded = root.encode().unwrap();
        assert_eq!(
            Cursor::decode(&encoded, snapshot, &root.query, Some(&target)).unwrap(),
            root
        );
        assert_eq!(
            Cursor::decode(&encoded, snapshot, &root.query, None),
            Err(QueryError::CursorQueryMismatch)
        );
        // Fixed header + target marker/key + eligibility/sort/projection + True.
        assert_eq!(encoded.len(), 166);
    }
}
