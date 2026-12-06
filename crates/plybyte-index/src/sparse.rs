//! Flat sparse singleton representation. Fingerprints are routing keys only.
use super::*;

#[derive(Debug)]
struct FlatRef {
    fingerprint: u64,
    game: GameId,
    ply: u32,
    next: u32,
    // zero = mainline; otherwise one-based offset into a length-prefixed path arena.
    path: u32,
}
#[derive(Default)]
pub(super) struct FlatSparse {
    entries: Vec<FlatRef>,
    paths: Vec<u32>,
    path_count: usize,
}
impl FlatSparse {
    pub fn push(&mut self, fingerprint: u64, hit: Hit) -> Result<()> {
        let path = if hit.variation.is_empty() {
            0
        } else {
            let offset = u32::try_from(self.paths.len())
                .ok()
                .and_then(|n| n.checked_add(1))
                .ok_or_else(|| Error::Invalid("sparse path arena overflow".into()))?;
            self.paths.push(
                u32::try_from(hit.variation.len())
                    .map_err(|_| Error::Invalid("sparse path length".into()))?,
            );
            self.paths.extend(hit.variation);
            self.path_count += 1;
            offset
        };
        self.entries.push(FlatRef {
            fingerprint,
            game: hit.game,
            ply: hit.ply,
            next: hit.next.map_or(0, |n| u32::from(n) + 1),
            path,
        });
        Ok(())
    }
    pub fn finish(&mut self) {
        self.entries.sort_unstable_by_key(|r| r.fingerprint);
        self.entries.shrink_to_fit();
        self.paths.shrink_to_fit();
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn posting_bytes(&self) -> usize {
        self.entries.len() * 15 + (self.paths.len() - self.path_count) * 4
    }
    pub fn allocated_bytes(&self) -> usize {
        self.entries.capacity() * std::mem::size_of::<FlatRef>() + self.paths.capacity() * 4
    }
    pub fn candidates(&self, fingerprint: u64) -> impl Iterator<Item = Result<Hit>> + '_ {
        let start = self
            .entries
            .partition_point(|r| r.fingerprint < fingerprint);
        let end = self
            .entries
            .partition_point(|r| r.fingerprint <= fingerprint);
        self.entries[start..end].iter().map(|r| {
            let variation = if r.path == 0 {
                vec![]
            } else {
                let offset = (r.path - 1) as usize;
                let len = *self
                    .paths
                    .get(offset)
                    .ok_or_else(|| Error::Corrupt("bad sparse path".into()))?
                    as usize;
                let end = (offset + 1)
                    .checked_add(len)
                    .ok_or_else(|| Error::Corrupt("bad sparse path".into()))?;
                self.paths
                    .get(offset + 1..end)
                    .ok_or_else(|| Error::Corrupt("bad sparse path".into()))?
                    .to_vec()
            };
            let next = if r.next == 0 {
                None
            } else {
                Some(
                    u16::try_from(r.next - 1)
                        .map_err(|_| Error::Corrupt("bad sparse move".into()))?,
                )
            };
            Ok(Hit {
                game: r.game,
                ply: r.ply,
                variation,
                next,
            })
        })
    }
}
