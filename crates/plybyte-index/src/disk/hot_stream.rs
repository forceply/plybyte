//! Ordered-input selected-hot-key bypass. Same physical postings as the ordinary builder.
use super::*;
pub(super) const MAX_KEYS: usize = 32;
const MAX_BUFFER_HITS: usize = 16384;
#[derive(Default)]
pub(super) struct State {
    pub(super) hits: Vec<Hit>,
    last: Option<GameId>,
    games: usize,
    pub(super) observations: u64,
    blocks: u64,
    accumulator: sidecar::HotAccumulator,
}
impl State {
    fn flush(
        &mut self,
        key: &Key,
        write: &mut impl FnMut(&[u8], &[u8]) -> Result<()>,
    ) -> Result<()> {
        let last = self.hits.last().ok_or_else(|| err("empty hot block"))?.game;
        write(&block_key(&prefix(2, &key.0), last), &block(&self.hits)?)?;
        self.hits.clear();
        self.games = 0;
        self.blocks += 1;
        Ok(())
    }
    pub(super) fn push(
        &mut self,
        key: &Key,
        hit: Hit,
        numeric: metadata::Numeric,
        cancel: &Cancel,
        write: &mut impl FnMut(&[u8], &[u8]) -> Result<()>,
    ) -> Result<()> {
        cancel.check()?;
        if self.last != Some(hit.game) {
            if self.games == BLOCK_GAMES {
                self.flush(key, write)?;
            }
            self.games += 1;
            self.last = Some(hit.game);
        }
        if self.hits.len() >= MAX_BUFFER_HITS {
            return Err(Error::Invalid("hot posting occurrence cap exceeded".into()));
        }
        self.accumulator.observe(&hit, numeric);
        self.observations += 1;
        self.hits.push(hit);
        Ok(())
    }
    pub(super) fn finish(
        mut self,
        key: &Key,
        write: &mut impl FnMut(&[u8], &[u8]) -> Result<()>,
        stats: &mut DiskBuildStats,
        selected_hot: bool,
    ) -> Result<()> {
        if self.observations == 0 {
            return Ok(());
        }
        let n = self.accumulator.counts();
        let mut header = Vec::new();
        for count in n {
            header.extend(count.to_le_bytes());
        }
        if self.blocks == 0 {
            header.push(0);
            header.extend(block(&self.hits)?);
            self.blocks += 1;
        } else {
            header.push(1);
            if !self.hits.is_empty() {
                self.flush(key, write)?;
            }
        }
        write(&prefix(1, &key.0), &header)?;
        if self.observations >= 128 {
            let (bitmap, cache) = self.accumulator.encode()?;
            for (tag, data) in [(4, bitmap), (5, cache)] {
                let k = prefix(tag, &key.0);
                write(&k, &data)?;
                stats.sidecar_bytes += (k.len() + data.len()) as u64;
            }
        }
        stats.positions += 1;
        stats.observe_frequency(key, self.observations);
        if selected_hot {
            stats.streamed_hot_positions += 1;
            stats.streamed_hot_hits += self.observations;
        }
        stats.blocks += self.blocks;
        Ok(())
    }
}
pub(super) struct HotStreams(BTreeMap<Key, State>);
impl HotStreams {
    pub fn new(keys: Vec<Key>) -> Result<Self> {
        if keys.len() > MAX_KEYS {
            return Err(Error::Invalid("too many streaming hot positions".into()));
        }
        let mut map = BTreeMap::new();
        for key in keys {
            if map.insert(key, State::default()).is_some() {
                return Err(Error::Invalid("duplicate hot position".into()));
            }
        }
        Ok(Self(map))
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn contains(&self, k: &Key) -> bool {
        self.0.contains_key(k)
    }
    pub fn push(
        &mut self,
        k: &Key,
        h: Hit,
        n: metadata::Numeric,
        c: &Cancel,
        write: &mut impl FnMut(&[u8], &[u8]) -> Result<()>,
        stats: &mut DiskBuildStats,
    ) -> Result<()> {
        let state = self.0.get_mut(k).unwrap();
        state.push(k, h, n, c, write)?;
        stats.peak_hot_buffer_hits = stats.peak_hot_buffer_hits.max(state.hits.len());
        Ok(())
    }
    pub fn finish(
        self,
        c: &Cancel,
        write: &mut impl FnMut(&[u8], &[u8]) -> Result<()>,
        stats: &mut DiskBuildStats,
    ) -> Result<()> {
        for (k, state) in self.0 {
            c.check()?;
            state.finish(&k, write, stats, true)?;
        }
        Ok(())
    }
}
