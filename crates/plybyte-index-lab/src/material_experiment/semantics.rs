// SPDX-License-Identifier: MIT
// Original material search by Tulio Vianna, corrected by CBVault contributors.
// Board semantics are now imported from P0's shared chessdb-core-poc.
// This flat query is an internal native qualification adapter, not a public
// nominal contract. Windows remain separate from the shared board condition.
use crate::advanced::MoveNumbering;
pub use chessdb_core_poc::material::{Count, Material, MaterialCondition, PawnFlags, SideMaterial};
use gigachess::Board;
use plybyte_core::{Error, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaterialQuery {
    /// White's boxes.
    pub white: SideMaterial,
    /// Black's boxes.
    pub black: SideMaterial,
    /// "Ignore colours".
    pub ignore_colours: bool,
    /// "Difference": Black's boxes hold Black's count minus White's.
    pub difference: bool,
    /// "Total": White's boxes hold both sides together.
    pub total: bool,
    /// "Tablebases": refused, its meaning is not established.
    pub tablebases: bool,
    /// "Opposite bishops".
    pub opposite_bishops: bool,
    /// "Even bishops".
    pub even_bishops: bool,
    /// "Good bishop".
    pub good_bishop: bool,
    /// "Bad bishop".
    pub bad_bishop: bool,
    /// "Blocked": refused, no reading measured matches ChessBase.
    pub blocked: bool,
    /// "Not blocked": refused, ChessBase's two descriptions disagree.
    pub not_blocked: bool,
    /// "Symmetric".
    pub symmetric: bool,
    /// "Not symmetric".
    pub not_symmetric: bool,
    /// "Both wings".
    pub both_wings: bool,
    /// "One wing".
    pub one_wing: bool,
    /// "Length": consecutive positions (plies) the material must stand in.
    pub length: u16,
    /// "Last": the last counted move number.
    pub last: u16,
    /// How move numbers are assigned, as on the "Position" page.
    pub numbering: MoveNumbering,
}

impl Default for MaterialQuery {
    fn default() -> MaterialQuery {
        MaterialQuery {
            white: SideMaterial::default(),
            black: SideMaterial::default(),
            ignore_colours: false,
            difference: false,
            total: false,
            tablebases: false,
            opposite_bishops: false,
            even_bishops: false,
            good_bishop: false,
            bad_bishop: false,
            blocked: false,
            not_blocked: false,
            symmetric: false,
            not_symmetric: false,
            both_wings: false,
            one_wing: false,
            length: 1,
            last: 999,
            numbering: MoveNumbering::default(),
        }
    }
}

pub(super) fn map_error(e: chessdb_core_poc::query::QueryError) -> Error {
    use chessdb_core_poc::query::QueryError;
    match e {
        QueryError::Unsupported(s) => Error::Unsupported(s),
        QueryError::Invalid(s) => Error::Invalid(s.into()),
        _ => Error::Invalid(e.to_string()),
    }
}

impl MaterialQuery {
    /// Native-only compatibility adapter. The canonical board condition
    /// is shared; no second matcher or count validation is maintained.
    pub fn from_condition(
        condition: MaterialCondition,
        length: u16,
        last: u16,
        numbering: MoveNumbering,
    ) -> Self {
        Self {
            white: condition.white,
            black: condition.black,
            ignore_colours: condition.ignore_colours,
            difference: condition.difference,
            total: condition.total,
            tablebases: condition.tablebases,
            opposite_bishops: condition.opposite_bishops,
            even_bishops: condition.even_bishops,
            good_bishop: condition.good_bishop,
            bad_bishop: condition.bad_bishop,
            blocked: condition.blocked,
            not_blocked: condition.not_blocked,
            symmetric: condition.symmetric,
            not_symmetric: condition.not_symmetric,
            both_wings: condition.both_wings,
            one_wing: condition.one_wing,
            length,
            last,
            numbering,
        }
    }
    pub fn condition(&self) -> MaterialCondition {
        MaterialCondition {
            white: self.white,
            black: self.black,
            ignore_colours: self.ignore_colours,
            difference: self.difference,
            total: self.total,
            tablebases: self.tablebases,
            opposite_bishops: self.opposite_bishops,
            even_bishops: self.even_bishops,
            good_bishop: self.good_bishop,
            bad_bishop: self.bad_bishop,
            blocked: self.blocked,
            not_blocked: self.not_blocked,
            symmetric: self.symmetric,
            not_symmetric: self.not_symmetric,
            both_wings: self.both_wings,
            one_wing: self.one_wing,
        }
    }
    pub fn from_board(board: &Board) -> Self {
        Self::from_condition(
            MaterialCondition::from_board(board),
            1,
            999,
            MoveNumbering::default(),
        )
    }
    pub fn validate(&self) -> Result<()> {
        self.condition().validate().map_err(map_error)?;
        if self.length == 0 || self.last == 0 {
            return Err(Error::Invalid(
                "Length and Last need to be at least 1".into(),
            ));
        }
        Ok(())
    }
}

/// Public shared material fields projected in the established summary order.
pub(super) fn side_counts(s: &SideMaterial) -> [Option<Count>; 7] {
    [
        s.queens, s.rooks, s.bishops, s.knights, s.pawns, s.minors, s.total,
    ]
}

/// Optional sidecar experiment: use shared predicates, compiled once.
/// No private pawn-geometry implementation remains in the native crate.
pub(super) fn pawn_shape_mask(board: &Board) -> u16 {
    static TESTS: std::sync::OnceLock<[Material; 10]> = std::sync::OnceLock::new();
    let tests = TESTS.get_or_init(|| {
        std::array::from_fn(|i| {
            let mut q = MaterialCondition::default();
            let s = if i < 5 { &mut q.white } else { &mut q.black };
            match i % 5 {
                0 => s.pawn_flags.doubled = Some(true),
                1 => s.pawn_flags.passed = Some(true),
                2 => s.pawn_flags.connected = Some(true),
                3 => s.pawn_flags.isolated = Some(true),
                _ => s.pawn_flags.backward = Some(true),
            }
            Material::new(&q).expect("valid fixed pawn feature")
        })
    });
    tests
        .iter()
        .enumerate()
        .fold(0, |mask, (i, p)| mask | (u16::from(p.holds(board)) << i))
}
#[cfg(test)]
mod tests {
    use super::*;
    use gigachess::fen::parse_fen;

    fn holds(q: &MaterialQuery, fen: &str) -> bool {
        Material::new(&q.condition())
            .unwrap()
            .holds(&parse_fen(fen).unwrap())
    }

    fn rook_endings() -> MaterialQuery {
        let side = SideMaterial {
            queens: Some(Count::exactly(0)),
            rooks: Some(Count::exactly(1)),
            minors: Some(Count::exactly(0)),
            ..SideMaterial::default()
        };
        MaterialQuery {
            white: side,
            black: side,
            ..MaterialQuery::default()
        }
    }

    #[test]
    fn counts_minors_and_total() {
        let q = rook_endings();
        assert!(holds(&q, "6k1/5ppp/8/8/8/8/r4PPP/R5K1 w - - 0 1"));
        assert!(
            !holds(&q, "6k1/5ppp/8/8/8/8/r4PPP/RB4K1 w - - 0 1"),
            "a white bishop"
        );
        let mut q = MaterialQuery::default();
        q.white.total = Some(Count::exactly(1));
        q.black.total = Some(Count::exactly(2));
        assert!(
            !holds(&q, "4k3/4p3/8/8/8/8/4P3/4K3 w - - 0 1"),
            "the black total is the king alone"
        );
        assert!(
            holds(&q, "4k3/4p3/8/8/8/8/4P3/4K1n1 w - - 0 1"),
            "king and knight, pawns not counted"
        );
    }

    #[test]
    fn ignore_colours_difference_and_total() {
        let mut q = MaterialQuery::default();
        q.white.rooks = Some(Count::exactly(1));
        q.black.rooks = Some(Count::exactly(0));
        let black_rook = "4k3/8/8/8/8/8/r7/4K3 w - - 0 1";
        assert!(!holds(&q, black_rook));
        q.ignore_colours = true;
        assert!(holds(&q, black_rook));

        // Black has a pawn for the exchange: a rook down, a pawn up.
        let mut q = MaterialQuery {
            difference: true,
            ..MaterialQuery::default()
        };
        q.black.rooks = Some(Count::exactly(-1));
        q.black.pawns = Some(Count::exactly(1));
        assert!(holds(&q, "4k3/pp6/8/8/8/8/P7/R3K3 w - - 0 1"));
        assert!(!holds(&q, "4k3/p7/8/8/8/8/P7/R3K3 w - - 0 1"));

        let mut q = MaterialQuery {
            total: true,
            ..MaterialQuery::default()
        };
        q.white.rooks = Some(Count::exactly(2));
        assert!(
            holds(&q, "4k3/8/8/8/8/8/r7/R3K3 w - - 0 1"),
            "one rook each makes two"
        );
    }

    #[test]
    fn pawn_boxes() {
        let side = |flags: PawnFlags| MaterialQuery {
            white: SideMaterial {
                pawn_flags: flags,
                ..SideMaterial::default()
            },
            ..MaterialQuery::default()
        };
        let yes = Some(true);
        let no = Some(false);
        // White: a2 (isolated, passed), c2 c3 (doubled), e4 backward-free.
        let fen = "4k3/8/8/8/8/2P5/P1P5/4K3 w - - 0 1";
        assert!(holds(
            &side(PawnFlags {
                doubled: yes,
                ..PawnFlags::default()
            }),
            fen
        ));
        assert!(holds(
            &side(PawnFlags {
                isolated: yes,
                passed: yes,
                ..PawnFlags::default()
            }),
            fen
        ));
        assert!(!holds(
            &side(PawnFlags {
                connected: yes,
                ..PawnFlags::default()
            }),
            fen
        ));
        assert!(holds(
            &side(PawnFlags {
                doubled: no,
                ..PawnFlags::default()
            }),
            "4k3/8/8/8/8/8/PP6/4K3 w - - 0 1"
        ));
        // d3 behind c4 and e4, d4 attacked by the black pawn on c5: backward.
        let backward = "4k3/8/8/2p5/2P1P3/3P4/8/4K3 w - - 0 1";
        assert!(holds(
            &side(PawnFlags {
                backward: yes,
                ..PawnFlags::default()
            }),
            backward
        ));
        let supported = "4k3/8/8/2p5/2P1P3/3P4/8/4K3 w - - 0 1".replace("2P1P3/3P4", "2PPP3/8");
        assert!(holds(
            &side(PawnFlags {
                backward: no,
                ..PawnFlags::default()
            }),
            &supported
        ));
    }

    #[test]
    fn backward_pawns_only_consider_adjacent_files() {
        let q = MaterialQuery {
            white: SideMaterial {
                pawn_flags: PawnFlags {
                    backward: Some(true),
                    ..PawnFlags::default()
                },
                ..SideMaterial::default()
            },
            ..MaterialQuery::default()
        };
        assert!(holds(&q, "4k3/8/8/2p5/2P1P3/3P3P/8/4K3 w - - 0 1"));
        assert!(!holds(&q, "4k3/8/8/2p5/4P3/2PP3P/8/4K3 w - - 0 1"));
        // The same geometry with colours and ranks reversed.
        let q = MaterialQuery {
            white: SideMaterial::default(),
            black: q.white,
            ..q
        };
        assert!(holds(&q, "4k3/8/3p3p/2p1p3/2P5/8/8/4K3 b - - 0 1"));
    }

    #[test]
    fn combined_total_keeps_colour_independent_pawn_boxes() {
        let mut q = MaterialQuery {
            total: true,
            ignore_colours: true,
            ..MaterialQuery::default()
        };
        q.white.pawns = Some(Count::exactly(2));
        q.white.pawn_flags.doubled = Some(true);
        let fen = "4k3/p7/p7/8/8/8/8/4K3 w - - 0 1";
        assert!(q.validate().is_ok());
        assert!(holds(&q, fen));
        q.ignore_colours = false;
        assert!(!holds(&q, fen));
        q.difference = true;
        assert!(q.validate().is_err());
    }

    #[test]
    fn signed_counts_and_open_absolute_ranges() {
        let mut q = MaterialQuery::default();
        q.white.pawns = Some(Count {
            min: i8::MIN,
            max: 8,
        });
        assert!(q.validate().is_ok());
        q.white.pawns = Some(Count::exactly(-1));
        assert!(q.validate().is_err());
        q.white.pawns = None;
        q.black.rooks = Some(Count::exactly(-1));
        assert!(q.validate().is_err());
        q.difference = true;
        assert!(q.validate().is_ok());
    }

    #[test]
    fn right_column() {
        let q = MaterialQuery {
            opposite_bishops: true,
            ..MaterialQuery::default()
        };
        assert!(
            holds(&q, "4k3/8/8/8/8/8/8/2B1Kb2 w - - 0 1"),
            "c1 is dark, f1 light"
        );
        assert!(!holds(
            &MaterialQuery {
                even_bishops: true,
                ..MaterialQuery::default()
            },
            "4k3/8/8/8/8/8/8/2B1Kb2 w - - 0 1"
        ));
        // White bishop on light squares, white pawns on dark, black on light.
        let good = "4k3/8/p1p5/8/1P1P4/8/8/4KB2 w - - 0 1";
        assert!(holds(
            &MaterialQuery {
                good_bishop: true,
                ..MaterialQuery::default()
            },
            good
        ));
        assert!(!holds(
            &MaterialQuery {
                bad_bishop: true,
                ..MaterialQuery::default()
            },
            good
        ));
        let blocked = "4k3/8/8/2pp4/2PP4/8/8/4K3 w - - 0 1";
        assert!(holds(
            &MaterialQuery {
                symmetric: true,
                ..MaterialQuery::default()
            },
            blocked
        ));
        assert!(holds(
            &MaterialQuery {
                one_wing: true,
                ..MaterialQuery::default()
            },
            blocked
        ));
        assert!(!holds(
            &MaterialQuery {
                both_wings: true,
                ..MaterialQuery::default()
            },
            blocked
        ));
    }

    #[test]
    fn hopeless_and_refusals() {
        let mut q = MaterialQuery::default();
        q.white.pawns = Some(Count { min: 3, max: 8 });
        let m = Material::new(&q.condition()).unwrap();
        assert!(m.hopeless(&parse_fen("4k3/8/8/8/8/8/PP6/4K3 w - - 0 1").unwrap()));
        assert!(!m.hopeless(&parse_fen("4k3/8/8/8/8/8/PPP5/4K3 w - - 0 1").unwrap()));
        assert!(q.validate().is_ok());
        q.white.rooks = Some(Count { min: 2, max: 1 });
        assert!(q.validate().is_err());
        for refused in [
            MaterialQuery {
                tablebases: true,
                ..MaterialQuery::default()
            },
            MaterialQuery {
                blocked: true,
                ..MaterialQuery::default()
            },
            MaterialQuery {
                not_blocked: true,
                ..MaterialQuery::default()
            },
        ] {
            assert!(matches!(refused.validate(), Err(Error::Unsupported(_))));
        }
    }
}
