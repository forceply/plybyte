//! Benchmark-only normalized JSON Lines transport. Not a storage format.
use plybyte_core::*;
use std::io::{BufRead, Read, Write};
pub const TRANSPORT_VERSION: &str = "plybyte-jsonl-v1";
pub const MAX_RECORD_BYTES: usize = 32 << 20;
/// Read complete, strictly ascending nonzero ID records. Prefix callbacks may
/// run on an error. Input normalization and physical import are distinct.
pub fn read_records(
    mut input: impl BufRead,
    cancel: &Cancel,
    mut visit: impl FnMut(Game) -> Result<()>,
) -> Result<u64> {
    let mut line = Vec::new();
    let mut previous = 0;
    let mut count = 0;
    loop {
        cancel.check()?;
        line.clear();
        let n = (&mut input)
            .take((MAX_RECORD_BYTES + 1) as u64)
            .read_until(b'\n', &mut line)
            .map_err(|e| Error::Io(e.to_string()))?;
        if n == 0 {
            break;
        }
        if n > MAX_RECORD_BYTES {
            return Err(Error::Invalid("canonical record too large".into()));
        }
        let g: Game = serde_json::from_slice(&line).map_err(|e| Error::Invalid(e.to_string()))?;
        if g.header.id.0 <= previous {
            return Err(Error::Invalid(
                "canonical IDs must be positive and increasing".into(),
            ));
        }
        previous = g.header.id.0;
        visit(g)?;
        count += 1;
    }
    cancel.check()?;
    Ok(count)
}
/// Deterministic struct-field order and BTreeMap tag order from serde JSON.
/// Writer accepts a caller-validated game; do not time JSON as backend storage.
pub fn write_record(mut output: impl Write, game: &Game) -> Result<()> {
    if game.header.id.0 == 0 {
        return Err(Error::Invalid("zero canonical game ID".into()));
    }
    serde_json::to_writer(&mut output, game).map_err(|e| Error::Io(e.to_string()))?;
    output
        .write_all(b"\n")
        .map_err(|e| Error::Io(e.to_string()))
}
