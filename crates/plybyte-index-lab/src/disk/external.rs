//! Consume full-key ordered observations without retaining an entire posting.
use super::*;
pub(super) struct Output<'a, W> {
    page_capacity: usize,
    bits: u8,
    meta: &'a metadata::Metadata,
    cancel: &'a Cancel,
    write: &'a mut W,
    stats: &'a mut DiskBuildStats,
    current: Option<(Key, hot_stream::State)>,
    page: Vec<(u64, u64, Hit)>,
    page_bytes: usize,
}
impl<'a, W: FnMut(&[u8], &[u8]) -> Result<()>> Output<'a, W> {
    pub fn new(
        page_capacity: usize,
        bits: u8,
        meta: &'a metadata::Metadata,
        cancel: &'a Cancel,
        write: &'a mut W,
        stats: &'a mut DiskBuildStats,
    ) -> Self {
        Self {
            page_capacity,
            bits,
            meta,
            cancel,
            write,
            stats,
            current: None,
            page: Vec::new(),
            page_bytes: 0,
        }
    }
    fn flush_page(&mut self) -> Result<()> {
        self.stats.singleton_pages += singleton::write_pages(
            std::mem::take(&mut self.page),
            self.bits,
            self.page_capacity,
            self.cancel,
            &mut self.write,
        )?;
        self.page_bytes = 0;
        Ok(())
    }
    fn flush_key(&mut self) -> Result<()> {
        if let Some((key, mut state)) = self.current.take() {
            if state.observations == 1 {
                let (fp, suffix) = if self.bits == 128 {
                    key.fingerprint128()
                } else {
                    (key.fingerprint(self.bits), 0)
                };
                if self.page.len() >= self.page_capacity
                    && self.page.last().is_some_and(|(p, _, _)| *p != fp)
                {
                    self.flush_page()?;
                }
                let hit = state.hits.pop().unwrap();
                // Conservative maximum encoded size; do not allocate unbounded collision groups.
                self.page_bytes += 40 + hit.variation.len() * 5;
                if self.page_bytes > MAX_BLOCK {
                    return Err(Error::Invalid(
                        "external singleton collision page limit".into(),
                    ));
                }
                self.page.push((fp, suffix, hit));
                self.stats.positions += 1;
                self.stats.observe_frequency(&key, 1);
                self.stats.singletons += 1;
            } else {
                state.finish(&key, self.write, self.stats, false)?;
            }
        }
        Ok(())
    }
    pub fn push(&mut self, key: Key, hit: Hit) -> Result<()> {
        if self.current.as_ref().is_some_and(|(k, _)| *k != key) {
            self.flush_key()?;
        }
        let (key, state) = self
            .current
            .get_or_insert_with(|| (key, hot_stream::State::default()));
        let numeric = self.meta.get(hit.game)?;
        state.push(key, hit, numeric, self.cancel, self.write)
    }
    pub fn finish(mut self) -> Result<()> {
        self.flush_key()?;
        self.flush_page()
    }
}
