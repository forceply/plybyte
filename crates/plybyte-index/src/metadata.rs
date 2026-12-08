//! Numeric metadata projection and exact bitmap filter compilation.
use super::*;
use roaring::RoaringTreemap as Bitmap;

#[derive(Clone, Copy)]
pub(super) struct Numeric {
    pub result: Fact<Score>,
    pub ratings: [Option<u32>; 2],
}
#[derive(Default)]
pub(super) struct Metadata {
    rows: BTreeMap<GameId, Numeric>,
    universe: Bitmap,
    years: BTreeMap<u16, Bitmap>,
    white: BTreeMap<u32, Bitmap>,
    black: BTreeMap<u32, Bitmap>,
    results: [Bitmap; 5],
}
pub(super) fn result_idx(r: Fact<Score>) -> usize {
    match r {
        Fact::Value(Score::WhiteWin) => 0,
        Fact::Value(Score::BlackWin) => 1,
        Fact::Value(Score::Draw) => 2,
        Fact::Value(Score::Unfinished) => 3,
        _ => 4,
    }
}
fn range<T: Ord>(map: &BTreeMap<T, Bitmap>, min: T, max: T, cancel: &Cancel) -> Result<Bitmap> {
    let mut b = Bitmap::new();
    if min <= max {
        for (_, v) in map.range(min..=max) {
            cancel.check()?;
            b |= v;
        }
    }
    Ok(b)
}
impl Metadata {
    pub fn insert(&mut self, h: &Header) {
        self.insert_values(
            h.id,
            h.date.year_opt(),
            [known_rating(h.white_elo), known_rating(h.black_elo)],
            h.result,
        );
    }
    pub(super) fn insert_values(
        &mut self,
        id: GameId,
        year: Option<u16>,
        ratings: [Option<u32>; 2],
        result: Fact<Score>,
    ) {
        self.rows.insert(id, Numeric { result, ratings });
        let id = id.0;
        self.universe.insert(id);
        if let Some(y) = year {
            self.years.entry(y).or_default().insert(id);
        }
        if let Some(r) = ratings[0] {
            self.white.entry(r).or_default().insert(id);
        }
        if let Some(r) = ratings[1] {
            self.black.entry(r).or_default().insert(id);
        }
        self.results[result_idx(result)].insert(id);
    }
    pub fn get(&self, id: GameId) -> Result<Numeric> {
        self.rows
            .get(&id)
            .copied()
            .ok_or(Error::Corrupt("missing indexed metadata".into()))
    }
    /// None means the complete expression cannot be evaluated by these indexes.
    /// Never complement or union an incomplete candidate set.
    pub fn select(&self, f: &Filter, cancel: &Cancel) -> Result<Option<Bitmap>> {
        cancel.check()?;
        Ok(Some(match f {
            Filter::All => self.universe.clone(),
            Filter::Text { .. } => return Ok(None),
            Filter::Year { min, max } => range(&self.years, *min, *max, cancel)?,
            Filter::EloBoth { min, max } => {
                range(&self.white, u32::from(*min), u32::from(*max), cancel)?
                    & range(&self.black, u32::from(*min), u32::from(*max), cancel)?
            }
            Filter::Result(r) => self.results[result_idx(*r)].clone(),
            Filter::And(fs) => {
                let mut b = self.universe.clone();
                for f in fs {
                    let Some(s) = self.select(f, cancel)? else {
                        return Ok(None);
                    };
                    b &= s;
                }
                b
            }
            Filter::Or(fs) => {
                let mut b = Bitmap::new();
                for f in fs {
                    let Some(s) = self.select(f, cancel)? else {
                        return Ok(None);
                    };
                    b |= s;
                }
                b
            }
            Filter::Not(f) => {
                let Some(s) = self.select(f, cancel)? else {
                    return Ok(None);
                };
                &self.universe - &s
            }
        }))
    }
    /// Conservative superset for conjunctions containing text predicates.
    /// Incomplete OR/NOT must never exclude valid matches.
    pub fn candidate(&self, f: &Filter, cancel: &Cancel) -> Result<Option<Bitmap>> {
        if let Some(exact) = self.select(f, cancel)? {
            return Ok(Some(exact));
        }
        match f {
            Filter::And(fs) => {
                let mut candidate: Option<Bitmap> = None;
                for f in fs {
                    if let Some(next) = self.candidate(f, cancel)? {
                        candidate = Some(match candidate {
                            Some(b) => b & next,
                            None => next,
                        });
                    }
                }
                Ok(candidate)
            }
            Filter::Or(fs) => {
                let mut candidate = Bitmap::new();
                for f in fs {
                    let Some(next) = self.candidate(f, cancel)? else {
                        return Ok(None);
                    };
                    candidate |= next;
                }
                Ok(Some(candidate))
            }
            _ => Ok(None),
        }
    }
    pub fn bytes(&self) -> usize {
        self.rows.len() * (std::mem::size_of::<GameId>() + std::mem::size_of::<Numeric>())
            + self.universe.serialized_size()
            + self
                .years
                .values()
                .chain(self.white.values())
                .chain(self.black.values())
                .chain(self.results.iter())
                .map(Bitmap::serialized_size)
                .sum::<usize>()
            + self.years.len() * 2
            + (self.white.len() + self.black.len()) * 4
    }
}
