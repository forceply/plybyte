/// A necessary positive numeric condition only. The existing secondary
/// keys represent the exact stored u16 values; never use the legacy
/// lowercasing index for shared folded text. Ignore OR and NOT completely.
/// Every candidate must still pass the shared canonical evaluator.
pub(crate) fn shared_required_number_ranges(
    expression: &chessdb::query::Expr<chessdb::query::RecordAtom>,
) -> Vec<(Vec<u8>, Vec<u8>)> {
    use chessdb::query::{Expr, MetadataAtom, NumberField, RecordAtom};
    fn visit(e: &Expr<RecordAtom>, out: &mut Vec<(u8, u16, u16)>) {
        match e {
            Expr::All(v) => {
                for e in v {
                    visit(e, out);
                }
            }
            Expr::Atom(RecordAtom::Metadata(MetadataAtom::Number { field, min, max })) => {
                let field = match field {
                    NumberField::Year => YEAR,
                    _ => return,
                };
                let Ok(lo) = u16::try_from(min.unwrap_or(0)) else {
                    return;
                };
                let hi = max.unwrap_or(u32::from(u16::MAX)).min(u32::from(u16::MAX)) as u16;
                if lo <= hi && (lo != 0 || hi != u16::MAX) {
                    out.push((field, lo, hi));
                }
            }
            // Caller certifies the narrow domain and total metadata predicates.
            // Retain the established bounded and open-ended native range paths.
            Expr::Atom(RecordAtom::Metadata(MetadataAtom::Rating { side, kind, min, max }))
                if *kind == chessdb::metadata::RatingKind::ELO =>
            {
                let hi = max.unwrap_or(u32::from(u16::MAX)).min(u32::from(u16::MAX)) as u16;
                let Ok(lo) = u16::try_from(min.unwrap_or(0)) else { return; };
                if lo > 0 && lo <= hi {
                    let field = match side {
                        chessdb::metadata::PlayerSide::White => WELO,
                        chessdb::metadata::PlayerSide::Black => BELO,
                    };
                    out.push((field, lo, hi));
                }
            }
            _ => {}
        }
    }
    let mut ranges = Vec::new();
    visit(expression, &mut ranges);
    // Test the year range first (few populated years), then narrow Elo ranges.
    ranges.sort_unstable_by_key(|&(field, lo, hi)| (field != YEAR, hi - lo, field, lo));
    ranges.dedup();
    ranges
        .into_iter()
        .map(|(field, lo, hi)| (number(field, lo), successor(number(field, hi))))
        .collect()
}
