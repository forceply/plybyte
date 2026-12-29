//! Direct native ChessBase import with committed-prefix coverage receipts.
use crate::{
    cbvault_bridge::{NativeCatalogue, NativeCoverage},
    *,
};
use std::{cell::RefCell, path::Path};

/// Coverage is for records actually committed, never a decoded but uncommitted batch.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct ChessBaseImportReport {
    pub committed: u64,
    pub snapshot: Snapshot,
    pub coverage: NativeCoverage,
    pub catalogue: Option<NativeCatalogue>,
}
#[derive(Debug)]
pub struct ChessBaseImportFailure {
    pub progress: Box<ChessBaseImportReport>,
    pub error: Error,
}
impl std::fmt::Display for ChessBaseImportFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "ChessBase import stopped after {} committed records: {}; coverage: {:?}",
            self.progress.committed, self.error, self.progress.coverage
        )
    }
}
impl std::error::Error for ChessBaseImportFailure {}
pub fn import_chessbase(
    db: &NativeDatabase,
    path: &Path,
    scope: records::Eligibility,
    batch: usize,
    c: &Cancel,
) -> std::result::Result<ChessBaseImportReport, ChessBaseImportFailure> {
    import_chessbase_with_progress(db, path, scope, batch, c, |_| Ok(()))
}
/// Observe the durable committed prefix, including known projection omissions.
pub fn import_chessbase_with_progress(
    db: &NativeDatabase,
    path: &Path,
    scope: records::Eligibility,
    batch: usize,
    c: &Cancel,
    mut on_commit: impl FnMut(&ChessBaseImportReport) -> Result<()>,
) -> std::result::Result<ChessBaseImportReport, ChessBaseImportFailure> {
    let expected = db.snapshot_id().map_err(|error| ChessBaseImportFailure {
        progress: Box::new(ChessBaseImportReport {
            committed: 0,
            snapshot: Snapshot {
                source: [0; 16],
                generation: 0,
            },
            coverage: NativeCoverage::default(),
            catalogue: None,
        }),
        error,
    })?;
    let catalogue = RefCell::new(None);
    let pending = RefCell::new(NativeCoverage::default());
    let committed = RefCell::new(NativeCoverage::default());
    let result = db.import_batches_with_progress(
        expected,
        batch,
        c,
        |p| {
            committed
                .borrow_mut()
                .accumulate(&std::mem::take(&mut *pending.borrow_mut()));
            on_commit(&ChessBaseImportReport {
                committed: p.committed,
                snapshot: p.snapshot,
                coverage: committed.borrow().clone(),
                catalogue: None,
            })
        },
        |visit| {
            let observed = cbvault_bridge::stream_playable_records(path, scope, c, |r| {
                pending.borrow_mut().accumulate(&r.coverage);
                visit(Mutation::InsertRecord(r.record))
            })?;
            *catalogue.borrow_mut() = Some(observed);
            Ok(())
        },
    );
    let coverage = committed.into_inner();
    match result {
        Ok(p) => Ok(ChessBaseImportReport {
            committed: p.committed,
            snapshot: p.snapshot,
            coverage,
            catalogue: catalogue.into_inner(),
        }),
        Err(e) => Err(ChessBaseImportFailure {
            progress: Box::new(ChessBaseImportReport {
                committed: e.progress.committed,
                snapshot: e.progress.snapshot,
                coverage,
                catalogue: None,
            }),
            error: e.error,
        }),
    }
}
