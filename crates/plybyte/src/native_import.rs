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
    import_chessbase_with_progress(db, path, scope, batch, c, |_| Ok(()))
}
/// Observe the committed prefix of the native ChessBase import.
pub fn import_chessbase_with_progress(
    db: &NativeDatabase,
    path: &Path,
    scope: records::RecordScope,
    batch: usize,
    c: &Cancel,
    on_commit: impl FnMut(ImportReport) -> Result<()>,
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
    db.import_batches_with_progress(expected, batch, c, on_commit, |visit| {
        cbvault_bridge::stream_playable_records(path, scope, c, |r| {
            visit(Mutation::InsertRecord(r))
        })?;
        Ok(())
    })
}
