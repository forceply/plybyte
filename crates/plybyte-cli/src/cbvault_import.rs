//! Direct native ChessBase import with committed-prefix coverage receipts.
use cbvault::logical::{NativeCatalogue, NativeCoverage};
use plybyte::*;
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
            let observed = cbvault::logical::stream_playable_records(path, scope, c, |r| {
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

/// Direct borrowed source summary, preserving the original all-or-error complete stream.
pub fn native_summary(path: &Path, c: &Cancel) -> Result<(u64, u64, u64)> {
    struct Sink<'a> {
        cancel: &'a Cancel,
        failure: Option<Error>,
    }
    impl cbvault::bridge::GameSink for Sink<'_> {
        fn wants_keys(&self) -> bool {
            false
        }
        fn cancelled(&self) -> bool {
            self.failure.is_some() || self.cancel.check().is_err()
        }
        fn game(&mut self, _: cbvault::bridge::GameRef<'_>) {}
        fn failed(&mut self, id: u32, e: &cbvault::bridge::Error) {
            if self.failure.is_none() {
                self.failure = Some(Error::Corrupt(format!("native record {id}: {e}")));
            }
        }
    }
    c.check()?;
    let db = cbvault::bridge::Database::open(path).map_err(|e| Error::Io(e.to_string()))?;
    let mut sink = Sink {
        cancel: c,
        failure: None,
    };
    let stats = cbvault::bridge::for_each_game(&db, &mut sink)
        .map_err(|e| Error::Corrupt(e.to_string()))?;
    if let Some(error) = sink.failure {
        return Err(error);
    }
    c.check()?;
    if !stats.complete || stats.failures != 0 {
        return Err(Error::Corrupt("incomplete native stream".into()));
    }
    Ok((stats.games, stats.plies, stats.skipped))
}
