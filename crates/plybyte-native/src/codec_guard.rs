//! Allocation/depth preflight for the fixed-width, little-endian PBX2
//! bincode representation. This is a research format, not an interchange ABI.
//! Walk borrowed bytes before serde can allocate from untrusted lengths.
use crate::Result;
pub const MAX_RECORD_BYTES: usize = 32 << 20;
const MAX_ITEMS: usize = 1_000_000;
const MAX_DEPTH: usize = 64;
struct Guard<'a> {
    rest: &'a [u8],
    items: usize,
}
impl<'a> Guard<'a> {
    fn new(rest: &'a [u8]) -> Result<Self> {
        if rest.len() > MAX_RECORD_BYTES {
            return Err("record too large".into());
        }
        Ok(Self { rest, items: 0 })
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (a, b) = self.rest.split_at_checked(n).ok_or("truncated PBX2")?;
        self.rest = b;
        Ok(a)
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into()?))
    }
    fn count(&mut self, minimum_bytes: usize) -> Result<usize> {
        let n = usize::try_from(u64::from_le_bytes(self.take(8)?.try_into()?))?;
        self.items = self.items.checked_add(n).ok_or("item count overflow")?;
        if self.items > MAX_ITEMS || n > self.rest.len() / minimum_bytes {
            return Err("PBX2 count exceeds bounded input".into());
        }
        Ok(n)
    }
    fn bytes(&mut self) -> Result<()> {
        let n = usize::try_from(u64::from_le_bytes(self.take(8)?.try_into()?))?;
        self.take(n)?;
        Ok(())
    }
    fn opt(&mut self, f: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        match self.u8()? {
            0 => Ok(()),
            1 => f(self),
            _ => Err("invalid option".into()),
        }
    }
    fn fixed(&mut self, n: usize) -> Result<()> {
        self.take(n)?;
        Ok(())
    }
    fn seq(
        &mut self,
        minimum_bytes: usize,
        mut f: impl FnMut(&mut Self) -> Result<()>,
    ) -> Result<()> {
        for _ in 0..self.count(minimum_bytes)? {
            f(self)?;
        }
        Ok(())
    }
    fn strings(&mut self) -> Result<()> {
        self.seq(8, Self::bytes)
    }
    fn words(&mut self) -> Result<usize> {
        let n = self.count(2)?;
        self.fixed(n * 2)?;
        Ok(n)
    }
    fn annotation(&mut self) -> Result<()> {
        self.strings()?;
        self.strings()?;
        self.words()?;
        Ok(())
    }
    fn line(&mut self, depth: usize) -> Result<()> {
        if depth > MAX_DEPTH {
            return Err("PBX2 variation depth".into());
        }
        self.strings()?;
        self.seq(34, |g| {
            g.fixed(2)?;
            g.annotation()?;
            g.seq(16, |g| g.line(depth + 1))
        })
    }
    fn finish(&self) -> Result<()> {
        if self.rest.is_empty() {
            Ok(())
        } else {
            Err("trailing PBX2 bytes".into())
        }
    }
}
pub fn header(bytes: &[u8]) -> Result<()> {
    let mut g = Guard::new(bytes)?;
    g.fixed(8)?; // ID
    for _ in 0..4 {
        g.opt(|g| g.fixed(8))?; // entity ID
        g.opt(Guard::bytes)?; // entity name
    }
    for size in [2, 1, 1] {
        g.opt(|g| g.fixed(size))?;
    }
    for _ in 0..2 {
        match g.u8()? {
            0 | 2 | 3 => (),
            1 => g.fixed(2)?,
            4 => g.fixed(4)?,
            _ => return Err("invalid rating tag".into()),
        }
    }
    if g.u32()? > 4 {
        return Err("invalid result".into());
    }
    g.opt(Guard::bytes)?; // ECO
    g.opt(Guard::bytes)?; // round
    g.seq(16, |g| {
        g.bytes()?;
        g.bytes()
    })?;
    g.fixed(4)?;
    g.finish()
}
pub fn body(bytes: &[u8]) -> Result<()> {
    let mut g = Guard::new(bytes)?;
    match g.u32()? {
        0 => {}
        1 => {
            g.bytes()?;
            if g.u8()? > 1 {
                return Err("invalid variant bool".into());
            }
        }
        2 => {
            let n = usize::try_from(u64::from_le_bytes(g.take(8)?.try_into()?))?;
            if n != 96 {
                return Err("invalid Board96 length".into());
            }
            g.fixed(n)?;
        }
        _ => return Err("invalid start discriminant".into()),
    }
    let words = g.words()?;
    g.strings()?;
    let mut previous = None;
    g.seq(36, |g| {
        let i = g.u32()? as usize;
        if i >= words || previous.is_some_and(|p| p >= i) {
            return Err("invalid sparse index".into());
        }
        previous = Some(i);
        g.annotation()?;
        g.seq(16, |g| g.line(1))
    })?;
    g.finish()
}
