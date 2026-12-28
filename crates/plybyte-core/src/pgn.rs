//! Native logical PGN interchange delegates all PGN syntax and chess replay
//! to PgnVault. This adapter only enforces PlyByte's existing bounds and
//! logical result mapping; no local PGN lexer, SAN resolver, or serializer.
use crate::{Cancel, Error, Fact, Game, GameId, Result, Score};
use pgnvault_core::{
    policy::{DiagnosticKind, NullMovePolicy, RecordStatus},
    source::scan_partition_reader_with_observer,
    writer::CanonicalWriterConfig,
};
use pgnvault_driver::interchange::{read_pgn_games_bytes, write_pgn_game, PgnInterchangeConfig};
use std::io::{self, BufRead, Read};
use std::ops::ControlFlow;

const MAX_TOKEN: usize = 1 << 20;
const MAX_RECORD_BYTES: usize = 32 << 20;
const MAX_DEPTH: usize = 128;

/// The native source can be interrupted between bounded reads, including a
/// long malformed or unterminated comment before a parsed-game callback.
struct CancelRead<'a, R> {
    reader: R,
    cancel: &'a Cancel,
}
impl<R: Read> Read for CancelRead<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.check().is_err() {
            return Err(io::Error::other("PGN import cancelled"));
        }
        self.reader.read(buf)
    }
}

fn config() -> PgnInterchangeConfig {
    let mut config = PgnInterchangeConfig::strict_canonical_interchange();
    let budget = &mut config.parse_options.budget;
    budget.max_tag_name_bytes = MAX_TOKEN;
    budget.max_tag_value_bytes = MAX_TOKEN;
    budget.max_comment_bytes = MAX_TOKEN;
    budget.max_rav_depth = MAX_DEPTH;
    // The previous reader bounded the raw 32 MiB record rather than the
    // number of tags/moves. Keep count limits subordinate to that raw cap.
    budget.max_tags_per_record = MAX_RECORD_BYTES;
    budget.max_moves_per_record = MAX_RECORD_BYTES;
    budget.max_working_memory_bytes = MAX_RECORD_BYTES;
    budget.stream_buffer_capacity = MAX_TOKEN + 4;
    config
}

/// Stream complete PGN games. PgnVault's record observer bounds raw input
/// before materializing a Game, retaining the historical 32 MiB per-record
/// ceiling. The PgnVault interchange parser processes each bounded slice
/// using the shared strict canonical preset. Earlier callbacks may have run
/// on a later error. IDs are one-based logical record ordinals.
pub fn read_pgn(
    input: impl BufRead,
    cancel: &Cancel,
    mut visit: impl FnMut(Game) -> Result<()>,
) -> Result<u64> {
    cancel.check()?;
    let cfg = config();
    let mut count = 0u64;
    let mut failure = None;
    let (_, _, report) = scan_partition_reader_with_observer(
        CancelRead {
            reader: input,
            cancel,
        },
        &cfg.parse_options,
        |span, bytes| {
            let parsed = (|| {
                cancel.check()?;
                if bytes.len() > MAX_RECORD_BYTES
                    || span
                        .trimmed_range
                        .end
                        .saturating_sub(span.preceding_gap.start)
                        > MAX_RECORD_BYTES as u64
                {
                    return Err(Error::ResourceLimit);
                }
                if !matches!(span.status, RecordStatus::Terminated(_)) {
                    return Err(Error::Invalid("incomplete or malformed PGN record".into()));
                }
                let expected_id = count
                    .checked_add(1)
                    .ok_or_else(|| Error::Invalid("PGN game count overflow".into()))?;
                // Do not forward any Game until an entire supplied slice has
                // been verified; a malformed record cannot be partially emitted.
                let mut game = None;
                let n = read_pgn_games_bytes(bytes, &cfg, cancel, |g| {
                    if game.replace(g).is_some() {
                        return Err(Error::Corrupt(
                            "PGN partition emitted multiple games".into(),
                        ));
                    }
                    Ok(())
                })?;
                if n != 1 {
                    return Err(Error::Corrupt("PGN partition emitted no game".into()));
                }
                let mut g =
                    game.ok_or_else(|| Error::Corrupt("PGN partition emitted no game".into()))?;
                g.header.id = GameId(expected_id);
                cancel.check()?;
                visit(g)?;
                count = expected_id;
                Ok(())
            })();
            match parsed {
                Ok(()) => ControlFlow::Continue(()),
                Err(e) => {
                    failure = Some(e);
                    ControlFlow::Break(())
                }
            }
        },
    );
    if let Some(error) = failure {
        return Err(error);
    }
    cancel.check()?;
    if report.cancelled {
        return Err(Error::Cancelled);
    }
    if report
        .diagnostics
        .iter()
        .any(|d| matches!(d.kind, DiagnosticKind::BudgetExceeded(_)))
    {
        return Err(Error::ResourceLimit);
    }
    if report.error_records > 0
        || report.incomplete_records > 0
        || !report.decoder_verified
        || report.observer_stopped
        || !report.diagnostics.is_empty()
    {
        let detail = report
            .diagnostics
            .first()
            .map(|d| format!("{:?}: {}", d.kind, d.detail))
            .unwrap_or_else(|| "incomplete or malformed PGN stream".into());
        if report
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, DiagnosticKind::IoError))
        {
            return Err(Error::Io(detail));
        }
        return Err(Error::Invalid(detail));
    }
    Ok(count)
}

/// `*` is Missing in PlyByte; exporting Unfinished would lose that fact.
/// Other representability checks are owned by PgnVault's shared writer.
pub fn write_pgn(game: &Game, out: impl io::Write, cancel: &Cancel) -> Result<()> {
    cancel.check()?;
    if matches!(game.header.result, Fact::Value(Score::Unfinished)) {
        return Err(Error::Unsupported(
            "result not faithfully representable in PGN",
        ));
    }
    write_pgn_game(
        game,
        out,
        &CanonicalWriterConfig::default(),
        NullMovePolicy::AllowAnalysis,
        cancel,
    )
}
