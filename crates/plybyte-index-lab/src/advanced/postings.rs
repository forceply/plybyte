//! Optional transposed reachability projection. This is a candidate index,
//! not a replacement for exact branch/window/persistence replay.
use super::*;
use roaring::RoaringTreemap as Bitmap;
pub struct FragmentPostings {
    id: SnapshotId,
    universe: Bitmap,
    ever: Vec<Bitmap>,
    always: Vec<Bitmap>,
}
impl FragmentPostings {
    pub(crate) fn new(id: SnapshotId) -> Self {
        Self {
            id,
            universe: Bitmap::new(),
            ever: vec![Bitmap::new(); 14 * 64],
            always: vec![Bitmap::new(); 14 * 64],
        }
    }
    pub fn snapshot(&self) -> SnapshotId {
        self.id
    }
    pub fn games(&self) -> u64 {
        self.universe.len()
    }
    /// Portable bitmap payload, not allocator/RSS or a persisted format size.
    pub fn payload_bytes(&self) -> usize {
        self.universe.serialized_size()
            + self
                .ever
                .iter()
                .chain(&self.always)
                .map(Bitmap::serialized_size)
                .sum::<usize>()
    }
    pub(crate) fn observe(
        &mut self,
        id: GameId,
        ever: [u64; 12],
        always: [u64; 12],
        c: &Cancel,
    ) -> Result<()> {
        c.check()?;
        if !self.universe.insert(id.0) {
            return Err(Error::Corrupt("duplicate fragment summary ID".into()));
        }
        for (values, postings) in [
            (lanes(ever), &mut self.ever),
            (lanes(always), &mut self.always),
        ] {
            for (lane, bits) in values.into_iter().enumerate() {
                let mut b = bits;
                while b != 0 {
                    let sq = b.trailing_zeros() as usize;
                    b &= b - 1;
                    postings[lane * 64 + sq].insert(id.0);
                }
            }
        }
        Ok(())
    }
    /// Orientation-local intersection, global OR and safe exclusion, then union
    /// across enabled orientations. No temporal correlation is assumed.
    pub fn candidates(&self, p: &CompiledFragment, c: &Cancel) -> Result<Bitmap> {
        c.check()?;
        let mut out = Bitmap::new();
        for o in &p.orientations {
            let mut req = Vec::new();
            let mut any = Bitmap::new();
            let mut banned = Vec::new();
            for i in 0..14 {
                c.check()?;
                for (mut bits, group) in [
                    (o.required[i], 0),
                    (o.alternatives[i], 1),
                    (o.forbidden[i], 2),
                ] {
                    while bits != 0 {
                        let sq = bits.trailing_zeros() as usize;
                        bits &= bits - 1;
                        let index = i * 64 + sq;
                        match group {
                            0 => req.push(&self.ever[index]),
                            1 => any |= &self.ever[index],
                            _ => banned.push(&self.always[index]),
                        }
                    }
                }
            }
            req.sort_unstable_by_key(|p| p.len());
            let mut set = if let Some(first) = req.first() {
                (*first).clone()
            } else {
                self.universe.clone()
            };
            for bitmap in req.iter().skip(1) {
                c.check()?;
                set &= *bitmap;
            }
            if o.has_or {
                set &= &any;
            }
            for bitmap in banned {
                c.check()?;
                set -= bitmap;
            }
            out |= &set;
        }
        c.check()?;
        Ok(out)
    }
}
