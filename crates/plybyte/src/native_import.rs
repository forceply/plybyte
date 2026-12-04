//! Stream complete native ChessBase playable records into bounded batches.
use crate::*;
use std::path::Path;
pub fn import_chessbase(
    db: &NativeDatabase,
    path: &Path,
    scope: records::RecordScope,
    batch: usize,
    c: &Cancel,
) -> std::result::Result<ImportReport, ImportFailure> {
    let expected = db.snapshot_id().map_err(|error| ImportFailure {
        progress: ImportReport {
            committed: 0,
            snapshot: SnapshotId {
                source: [0; 16],
                generation: 0,
            },
        },
        error,
    })?;
    db.import_batches(expected, batch, c, |visit| {
        cbvault_bridge::stream_playable_records(path, scope, c, |r| {
            visit(Mutation::InsertRecord(r))
        })?;
        Ok(())
    })
}
