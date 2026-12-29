//! Native application API. No selectable summary codec or engine.
use crate::unified_api::{
    validate_pbyte_path, CommitReceipt, DictionaryMaintenance, Mutation, MutationKey, Pinned,
    ProfileOptions, UnifiedLab,
};
#[cfg(feature = "research")]
use crate::unified_api::{FragmentDiagnostics, IndexOptions};
use plybyte_core::{records::PlayableRecord, *};
use plybyte_index::Source;
#[cfg(feature = "research")]
use plybyte_index::{
    advanced::{
        records::{CompiledMetadata, Criteria},
        CompiledFragment, FragmentQuery,
    },
    Pattern,
};
use std::{
    collections::BTreeMap,
    io::{BufRead, Write},
    path::Path,
    sync::OnceLock,
    time::Duration,
};

#[derive(Clone, Copy, Debug)]
pub struct NativeOptions {
    /// Address-space/map bound, not a preallocation target on official LMDB.
    pub map_bytes: usize,
    pub max_read_age: Duration,
}
impl Default for NativeOptions {
    fn default() -> Self {
        Self {
            map_bytes: 16usize * 1024 * 1024 * 1024,
            max_read_age: Duration::from_secs(120),
        }
    }
}
/// Supported native operations and the index coverage of one committed
/// snapshot. Limits describe the current handle, not global multiprocess
/// admission. They are not reservations or guarantees of free resources.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeCapabilities {
    pub snapshot: Snapshot,
    pub format_revision: u32,
    pub index_version: u16,
    pub runtime: (i32, i32, i32),
    pub writable: bool,
    pub profile: ProfileOptions,
    pub extended_occurrence_positions: u64,
    #[cfg(feature = "research")]
    pub indexes: IndexOptions,
    pub opening_cache_positions: usize,
    pub map_bytes: usize,
    pub max_read_age: Duration,
    pub max_local_readers: usize,
    pub max_queued_writers: usize,
    pub retained_growth_limit: u64,
    pub borrowed_mainline: bool,
    pub borrowed_variations: bool,
    pub borrowed_annotations: bool,
    pub durable_import_progress: bool,
    pub advanced_search: bool,
    pub online_map_resize: bool,
    /// Windows currently requires exclusive ownership by one public native handle.
    pub independent_process_sharing: bool,
}
pub use chessdb::write::{ImportFailure, ImportReport};
fn io(e: impl std::fmt::Display) -> Error {
    Error::Io(e.to_string())
}
/// A native handle. Use scoped snapshots rather than retaining mapped records
/// across threads or across transaction boundaries.
pub struct NativeDatabase {
    // Field order keeps the ownership handle alive until the native
    // environment is dropped. Explicit close also waits for native shutdown.
    inner: UnifiedLab,
    #[cfg(windows)]
    _owner: std::fs::File,
}

// Temporary public API admission boundary for the observed Windows
// multiprocess reliability failures. Do not change LMDB or its lock file.
#[cfg(windows)]
fn acquire_windows_owner(path: &Path) -> plybyte_core::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    let full = match path.canonicalize() {
        Ok(path) => path,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let parent = path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            parent.canonicalize().map_err(io)?.join(
                path.file_name()
                    .ok_or_else(|| Error::Invalid("database filename required".into()))?,
            )
        }
        Err(e) => return Err(io(e)),
    };
    let mut name = full.into_os_string();
    name.push(".plybyte-owner");
    // No truncation, deletion, payload or PID protocol. Windows releases
    // this exclusive open when the owning process exits, including crashes.
    // Keep the sidecar in place to avoid races with deletion/recreation.
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(Path::new(&name))
        .map_err(|e| match e.raw_os_error() {
            Some(32 | 33) => Error::Busy,
            _ => io(e),
        })
}
impl NativeDatabase {
    /// Create a new native `.pbyte` database using a qualified storage profile
    /// (`ProfileOptions::COMPACT`, `ProfileOptions::BALANCED` default, or
    /// `ProfileOptions::EXTENDED`).
    pub fn create(
        path: &Path,
        profile: ProfileOptions,
        options: NativeOptions,
    ) -> plybyte_core::Result<Self> {
        validate_pbyte_path(path)?;
        #[cfg(windows)]
        let owner = acquire_windows_owner(path)?;
        let mut source = [0; 16];
        getrandom::fill(&mut source).map_err(io)?;
        crate::unified_api::create_native_file(path, options.map_bytes)?;
        Ok(Self {
            inner: UnifiedLab::initialize_profile(
                path,
                source,
                profile,
                options.map_bytes,
                options.max_read_age,
            )?,
            #[cfg(windows)]
            _owner: owner,
        })
    }
    /// Research-only constructor for legacy Full / Reference comparison controls.
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn create_research_indexed(
        path: &Path,
        indexes: IndexOptions,
        options: NativeOptions,
    ) -> plybyte_core::Result<Self> {
        validate_pbyte_path(path)?;
        #[cfg(windows)]
        let owner = acquire_windows_owner(path)?;
        let mut source = [0; 16];
        getrandom::fill(&mut source).map_err(io)?;
        crate::unified_api::create_native_file(path, options.map_bytes)?;
        Ok(Self {
            inner: UnifiedLab::initialize_configured(
                path,
                source,
                indexes,
                options.map_bytes,
                options.max_read_age,
            )?,
            #[cfg(windows)]
            _owner: owner,
        })
    }
    pub fn open(path: &Path, options: NativeOptions) -> plybyte_core::Result<Self> {
        validate_pbyte_path(path)?;
        #[cfg(windows)]
        let owner = acquire_windows_owner(path)?;
        Ok(Self {
            inner: UnifiedLab::open_configured(
                path,
                None,
                false,
                options.map_bytes,
                options.max_read_age,
            )?,
            #[cfg(windows)]
            _owner: owner,
        })
    }
    pub fn open_read_only(path: &Path, options: NativeOptions) -> plybyte_core::Result<Self> {
        validate_pbyte_path(path)?;
        #[cfg(windows)]
        let owner = acquire_windows_owner(path)?;
        Ok(Self {
            inner: UnifiedLab::open_configured(
                path,
                None,
                true,
                options.map_bytes,
                options.max_read_age,
            )?,
            #[cfg(windows)]
            _owner: owner,
        })
    }
    pub fn runtime_version() -> (i32, i32, i32) {
        let v = heed::lmdb_version();
        (v.major, v.minor, v.patch)
    }
    pub fn read<T>(
        &self,
        c: &Cancel,
        f: impl FnOnce(&ReadSnapshot<'_>) -> plybyte_core::Result<T>,
    ) -> plybyte_core::Result<T> {
        self.inner.read_with_cancel(c, |p, c| {
            f(&ReadSnapshot {
                inner: p,
                cancel: c,
            })
        })
    }
    pub fn snapshot_id(&self) -> plybyte_core::Result<Snapshot> {
        self.read(&Cancel::default(), |s| Ok(s.id()))
    }
    pub fn profile(&self) -> plybyte_core::Result<ProfileOptions> {
        self.read(&Cancel::default(), |s| s.profile())
    }
    /// Inspect capabilities, actual format revision and active index
    /// coverage from the same snapshot. No changes to the database.
    pub fn capabilities(&self, c: &Cancel) -> plybyte_core::Result<NativeCapabilities> {
        let (read_only, map_bytes, limits) = self.inner.handle_configuration();
        self.read(c, |s| {
            Ok(NativeCapabilities {
                snapshot: s.id(),
                format_revision: s.inner.format_revision()?,
                index_version: s.inner.index_version()?,
                runtime: Self::runtime_version(),
                writable: !read_only,
                profile: s.profile()?,
                extended_occurrence_positions: s.extended_occurrence_positions()?,
                #[cfg(feature = "research")]
                indexes: s.indexes(),
                opening_cache_positions: s.opening_cache_count()?,
                map_bytes,
                max_read_age: limits.max_read_age,
                max_local_readers: limits.readers,
                max_queued_writers: limits.queued_writers,
                retained_growth_limit: limits.max_retained_growth,
                borrowed_mainline: true,
                borrowed_variations: true,
                borrowed_annotations: true,
                durable_import_progress: !read_only,
                advanced_search: true,
                online_map_resize: false,
                independent_process_sharing: !cfg!(windows),
            })
        })
    }
    /// All mutations commit in one durable transaction. A stale generation,
    /// invalid record, cancellation or map-full failure commits none.
    pub fn commit(
        &self,
        expected: Snapshot,
        mutations: Vec<Mutation>,
        c: &Cancel,
    ) -> plybyte_core::Result<(Snapshot, Vec<GameId>)> {
        self.inner.apply(expected, mutations, c)
    }
    /// Commit a mutation and its durable receipt in the same LMDB transaction.
    /// Retry with the identical key, original expected snapshot and batch to
    /// obtain the original outcome, even after later commits. Reuse with a
    /// different request returns Conflict. Query receipts before retrying if
    /// admission is busy or the handle is read-only.
    pub fn commit_idempotent(
        &self,
        expected: Snapshot,
        key: MutationKey,
        mutations: Vec<Mutation>,
        c: &Cancel,
    ) -> plybyte_core::Result<CommitReceipt> {
        self.inner.apply_idempotent(expected, key, mutations, c)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn configure_research_hybrid(
        &self,
        expected: Snapshot,
        starts: &[Start],
        c: &Cancel,
    ) -> plybyte_core::Result<Snapshot> {
        self.inner.configure_research_hybrid(expected, starts, c)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn configure_research_hybrid_auto(
        &self,
        expected: Snapshot,
        starts: &[Start],
        auto_hot: usize,
        c: &Cancel,
    ) -> plybyte_core::Result<Snapshot> {
        self.inner
            .configure_research_hybrid_auto(expected, starts, auto_hot, c)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn configure_research_hybrid_layout(
        &self,
        expected: Snapshot,
        starts: &[Start],
        auto_hot: usize,
        routed: bool,
        c: &Cancel,
    ) -> plybyte_core::Result<Snapshot> {
        self.inner
            .configure_research_hybrid_layout(expected, starts, auto_hot, routed, c)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn configure_research_summary(
        &self,
        expected: Snapshot,
        c: &Cancel,
    ) -> plybyte_core::Result<Snapshot> {
        self.inner.configure_research_summary(expected, c)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn configure_research_metadata(
        &self,
        expected: Snapshot,
        c: &Cancel,
    ) -> plybyte_core::Result<Snapshot> {
        self.inner.configure_research_metadata(expected, c)
    }
    /// Atomically transition this database to a qualified production profile
    /// (`Compact`, `Balanced`, or `Extended`) in one durable transaction.
    pub fn set_profile(
        &self,
        expected: Snapshot,
        profile: ProfileOptions,
        c: &Cancel,
    ) -> plybyte_core::Result<Snapshot> {
        self.inner.set_profile(expected, profile, c)
    }
    /// Isolated research-only cap experiment. Not a supported storage profile.
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn research_extended_cap(
        &self,
        expected: Snapshot,
        cap: u32,
        c: &Cancel,
    ) -> plybyte_core::Result<Snapshot> {
        self.inner.research_extended_cap(expected, cap, c)
    }
    /// Atomically rebuild all accelerators for the active production profile
    /// from authoritative logical records.
    pub fn rebuild_profile(
        &self,
        expected: Snapshot,
        c: &Cancel,
    ) -> plybyte_core::Result<Snapshot> {
        self.inner.rebuild_profile(expected, c)
    }
    /// Prepare and independently verify a compacted copy converted to `profile`
    /// without mutating the live source database.
    pub fn prepare_profile_copy(
        &self,
        expected: Snapshot,
        destination: &Path,
        profile: ProfileOptions,
        options: NativeOptions,
        c: &Cancel,
    ) -> plybyte_core::Result<Snapshot> {
        c.check()?;
        if self.snapshot_id()? != expected {
            return Err(Error::Conflict);
        }
        self.compact_copy(destination)?;
        c.check()?;
        let candidate = Self::open(destination, options)?;
        let result = (|| {
            if candidate.snapshot_id()? != expected {
                return Err(Error::Conflict);
            }
            let sid = candidate.set_profile(expected, profile, c)?;
            candidate.read(c, |s| {
                if s.id() != sid || s.profile()? != profile {
                    return Err(Error::Corrupt("candidate profile".into()));
                }
                s.verify()?;
                Ok(())
            })?;
            if self.snapshot_id()? != expected {
                return Err(Error::Conflict);
            }
            Ok(sid)
        })();
        candidate.close();
        result
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn set_indexes(
        &self,
        expected: Snapshot,
        indexes: IndexOptions,
        c: &Cancel,
    ) -> plybyte_core::Result<Snapshot> {
        self.inner.set_indexes(expected, indexes, c)
    }
    /// Optional exact opening aggregate cache, independent of postings.
    /// Empty selection removes it; ordinary aggregate calls use it automatically.
    pub fn configure_opening_cache(
        &self,
        expected: Snapshot,
        starts: &[Start],
        c: &Cancel,
    ) -> plybyte_core::Result<Snapshot> {
        self.inner.configure_opening_cache(expected, starts, c)
    }
    /// Replace the selected opening positions, reusing exact aggregates
    /// for retained keys in the current generation. Newly selected keys
    /// are built from complete occurrences, not just an opening window.
    /// Removing keys requires no game replay. Stale cache coverage is rebuilt.
    /// The caller chooses a bounded selection; this is not an LRU policy.
    pub fn update_opening_cache_selection(
        &self,
        expected: Snapshot,
        starts: &[Start],
        c: &Cancel,
    ) -> plybyte_core::Result<Snapshot> {
        self.inner
            .update_opening_cache_selection(expected, starts, c)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn rebuild_indexes(
        &self,
        expected: Snapshot,
        c: &Cancel,
    ) -> plybyte_core::Result<Snapshot> {
        self.inner.rebuild_indexes(expected, c)
    }
    pub fn reclaim_dictionary(
        &self,
        expected: Snapshot,
        c: &Cancel,
    ) -> plybyte_core::Result<(Snapshot, DictionaryMaintenance)> {
        self.inner.reclaim_dictionary(expected, c)
    }
    pub fn compact_copy(&self, path: &Path) -> plybyte_core::Result<u64> {
        validate_pbyte_path(path)?;
        #[cfg(windows)]
        let _destination_owner = acquire_windows_owner(path)?;
        self.inner.compact_copy(path)
    }
    /// Prepare and verify a separate native generation with new index coverage.
    /// Source transactions are unaffected. The destination must be a new path.
    /// On error after copying, a disposable unpromoted image can remain.
    /// Native compaction itself is noninterruptible; cancellation is checked
    /// before and after it and during index construction and verification.
    /// A caller must still compare the live source generation under its
    /// publication lock before adopting this candidate. Never replace a mapped file.
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn prepare_indexed_copy(
        &self,
        expected: Snapshot,
        destination: &Path,
        indexes: IndexOptions,
        options: NativeOptions,
        c: &Cancel,
    ) -> plybyte_core::Result<Snapshot> {
        c.check()?;
        if self.snapshot_id()? != expected {
            return Err(Error::Conflict);
        }
        self.compact_copy(destination)?;
        c.check()?;
        let candidate = Self::open(destination, options)?;
        let result = (|| {
            if candidate.snapshot_id()? != expected {
                return Err(Error::Conflict);
            }
            let sid = candidate.set_indexes(expected, indexes, c)?;
            candidate.read(c, |s| {
                if s.id() != sid || s.indexes() != indexes {
                    return Err(Error::Corrupt("candidate coverage".into()));
                }
                s.verify()?;
                Ok(())
            })?;
            // Avoid reporting a known stale candidate as ready.
            if self.snapshot_id()? != expected {
                return Err(Error::Conflict);
            }
            Ok(sid)
        })();
        candidate.close();
        result
    }
    pub fn allocated_bytes(&self) -> u64 {
        self.inner.physical_bytes()
    }
    pub fn close(self) {
        self.inner.close()
    }
    /// Stream source records into bounded durable batches. Failures report
    /// the committed prefix; never claim the entire import was atomic.
    pub fn import_batches(
        &self,
        expected: Snapshot,
        batch_size: usize,
        c: &Cancel,
        produce: impl FnOnce(
            &mut dyn FnMut(Mutation) -> plybyte_core::Result<()>,
        ) -> plybyte_core::Result<()>,
    ) -> std::result::Result<ImportReport, ImportFailure> {
        self.import_batches_with_progress(expected, batch_size, c, |_| Ok(()), produce)
    }
    /// Report the durable prefix after each committed insertion batch.
    /// The callback runs outside the write transaction. Returning an error
    /// stops the import, retaining the batch just committed in ImportFailure.
    /// Do not perform a competing write in the callback.
    pub fn import_batches_with_progress(
        &self,
        expected: Snapshot,
        batch_size: usize,
        c: &Cancel,
        mut on_commit: impl FnMut(ImportReport) -> plybyte_core::Result<()>,
        produce: impl FnOnce(
            &mut dyn FnMut(Mutation) -> plybyte_core::Result<()>,
        ) -> plybyte_core::Result<()>,
    ) -> std::result::Result<ImportReport, ImportFailure> {
        let mut progress = ImportReport {
            committed: 0,
            snapshot: expected,
        };
        if !(1..=2048).contains(&batch_size) {
            return Err(ImportFailure {
                progress,
                error: Error::Invalid("batch size 1..=2048".into()),
            });
        }
        let mut batch = Vec::with_capacity(batch_size);
        let mut flush =
            |batch: &mut Vec<Mutation>, progress: &mut ImportReport| -> plybyte_core::Result<()> {
                if batch.is_empty() {
                    return Ok(());
                }
                let (snapshot, ids) = self.commit(
                    progress.snapshot,
                    std::mem::replace(batch, Vec::with_capacity(batch_size)),
                    c,
                )?;
                progress.snapshot = snapshot;
                progress.committed += ids.len() as u64;
                on_commit(*progress)
            };
        let result = produce(&mut |m| {
            c.check()?;
            if !matches!(m, Mutation::Insert(_) | Mutation::InsertRecord(_)) {
                return Err(Error::Invalid("import accepts insertion only".into()));
            }
            batch.push(m);
            if batch.len() == batch_size {
                flush(&mut batch, &mut progress)?;
            }
            Ok(())
        })
        .and_then(|()| flush(&mut batch, &mut progress));
        result
            .map(|()| progress)
            .map_err(|error| ImportFailure { progress, error })
    }
    pub fn import_pgn(
        &self,
        input: impl BufRead,
        batch: usize,
        c: &Cancel,
    ) -> std::result::Result<ImportReport, ImportFailure> {
        self.import_pgn_with_progress(input, batch, c, |_| Ok(()))
    }
    pub fn import_pgn_with_progress(
        &self,
        input: impl BufRead,
        batch: usize,
        c: &Cancel,
        on_commit: impl FnMut(ImportReport) -> plybyte_core::Result<()>,
    ) -> std::result::Result<ImportReport, ImportFailure> {
        let expected = self.snapshot_id().map_err(|error| ImportFailure {
            progress: ImportReport {
                committed: 0,
                snapshot: Snapshot {
                    source: [0; 16],
                    generation: 0,
                },
            },
            error,
        })?;
        self.import_batches_with_progress(expected, batch, c, on_commit, |visit| {
            pgn::read_pgn(input, c, |g| visit(Mutation::Insert(g)))?;
            Ok(())
        })
    }
    /// Lossless logical exchange for playable records, including typed
    /// source facts and annotations. New database-local IDs are assigned.
    pub fn import_records(
        &self,
        input: impl BufRead,
        batch: usize,
        c: &Cancel,
    ) -> std::result::Result<ImportReport, ImportFailure> {
        self.import_records_with_progress(input, batch, c, |_| Ok(()))
    }
    pub fn import_records_with_progress(
        &self,
        mut input: impl BufRead,
        batch: usize,
        c: &Cancel,
        on_commit: impl FnMut(ImportReport) -> plybyte_core::Result<()>,
    ) -> std::result::Result<ImportReport, ImportFailure> {
        let expected = self.snapshot_id().map_err(|error| ImportFailure {
            progress: ImportReport {
                committed: 0,
                snapshot: Snapshot {
                    source: [0; 16],
                    generation: 0,
                },
            },
            error,
        })?;
        self.import_batches_with_progress(expected, batch, c, on_commit, |visit| {
            let mut line = Vec::new();
            loop {
                c.check()?;
                line.clear();
                // Bounded line reader: stop before allocating an unbounded JSON record.
                let n = std::io::Read::take(&mut input, 64 * 1024 * 1024 + 1)
                    .read_until(b'\n', &mut line)
                    .map_err(io)?;
                if n == 0 {
                    break;
                }
                if n > 64 * 1024 * 1024 {
                    return Err(Error::Invalid("canonical JSON record size".into()));
                }
                let r: PlayableRecord =
                    serde_json::from_slice(&line).map_err(|e| Error::Invalid(e.to_string()))?;
                visit(Mutation::InsertRecord(r))?;
            }
            Ok(())
        })
    }
}
/// A transaction-bound mainline. Only the small start descriptor is owned;
/// move words are read directly from the pinned native record. No annotation
/// or variation materialization, alignment assumption, or native pointer
/// escapes. The view cannot outlive the snapshot.
pub struct MainlineView<'a> {
    start: Start,
    words: &'a [u8],
}
impl MainlineView<'_> {
    pub fn start(&self) -> &Start {
        &self.start
    }
    pub fn len(&self) -> usize {
        self.words.len() / 2
    }
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
    pub fn moves(&self) -> impl ExactSizeIterator<Item = MoveWord> + DoubleEndedIterator + '_ {
        self.words
            .chunks_exact(2)
            .map(|w| u16::from_le_bytes([w[0], w[1]]))
    }
}

/// Borrowed move words for one alternative line. Paths supplied by
/// visit_variations identify the line exactly as in search occurrences.
#[derive(Clone, Copy)]
pub struct VariationView<'a> {
    words: &'a [u8],
}
impl VariationView<'_> {
    pub fn len(&self) -> usize {
        self.words.len() / 2
    }
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
    pub fn moves(&self) -> impl ExactSizeIterator<Item = MoveWord> + DoubleEndedIterator + '_ {
        self.words
            .chunks_exact(2)
            .map(|w| u16::from_le_bytes([w[0], w[1]]))
    }
}

/// A read-only view scoped to one native MVCC transaction.
pub struct ReadSnapshot<'a> {
    inner: &'a Pinned<'a>,
    cancel: &'a Cancel,
}
impl ReadSnapshot<'_> {
    pub fn id(&self) -> Snapshot {
        self.inner.id()
    }
    /// Recover a receipt visible in this snapshot. Receipts survive subsequent
    /// edits, deletion of inserted games, reopen and native compact copies.
    pub fn mutation_receipt(
        &self,
        key: MutationKey,
    ) -> plybyte_core::Result<Option<CommitReceipt>> {
        self.cancel.check()?;
        self.inner.mutation_receipt(key)
    }
    pub fn count(&self) -> plybyte_core::Result<u64> {
        self.inner.count()
    }
    pub fn opening_cache_count(&self) -> plybyte_core::Result<usize> {
        self.inner.opening_cache_count()
    }
    pub fn profile(&self) -> plybyte_core::Result<ProfileOptions> {
        self.inner.profile()
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn research_occurrence_digest(&self) -> plybyte_core::Result<[u8; 32]> {
        self.cancel.check()?;
        self.inner.research_occurrence_digest()
    }
    pub fn extended_occurrence_positions(&self) -> plybyte_core::Result<u64> {
        self.inner.extended_occurrence_positions()
    }
    /// Return whether `target` is covered by the Extended Balanced complete-occurrence
    /// accelerator in this snapshot. Uncovered positions use exact fallback.
    pub fn extended_covers_position(
        &self,
        target: &chessdb::query::ExactPosition,
    ) -> plybyte_core::Result<bool> {
        self.cancel.check()?;
        self.inner.extended_covers_position(target)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn indexes(&self) -> IndexOptions {
        self.inner.indexes()
    }
    pub fn header(&self, id: GameId) -> plybyte_core::Result<Header> {
        self.cancel.check()?;
        self.inner.header(id)
    }
    /// Read headers in exactly the caller's order, including duplicates.
    /// Requests are bounded to 10,000 IDs; only one 1,024-header window
    /// is retained for ordered scatter in the streaming variant.
    pub fn visit_headers(
        &self,
        ids: &[GameId],
        mut visit: impl FnMut(Header) -> plybyte_core::Result<()>,
    ) -> plybyte_core::Result<()> {
        self.cancel.check()?;
        if ids.len() > 10_000 {
            return Err(Error::Invalid("header batch limit (10000)".into()));
        }
        for chunk in ids.chunks(1024) {
            // Paired owned-header measurements at 100k/1M show modest
            // gains at 1024; smaller batches are inconsistent.
            if chunk.len() < 1024 || chunk.windows(2).all(|w| w[0] <= w[1]) {
                for &id in chunk {
                    visit(self.header(id)?)?;
                }
            } else {
                let mut order: Vec<_> = (0..chunk.len()).collect();
                order.sort_unstable_by_key(|&i| chunk[i]);
                let mut headers = Vec::with_capacity(chunk.len());
                headers.resize_with(chunk.len(), || None);
                for i in order {
                    headers[i] = Some(self.header(chunk[i])?);
                }
                for h in headers {
                    self.cancel.check()?;
                    visit(h.expect("complete batch permutation"))?;
                }
            }
        }
        Ok(())
    }
    pub fn headers(&self, ids: &[GameId]) -> plybyte_core::Result<Vec<Header>> {
        if ids.len() > 10_000 {
            return Err(Error::Invalid("header batch limit (10000)".into()));
        }
        let mut out = Vec::with_capacity(ids.len());
        self.visit_headers(ids, |h| {
            out.push(h);
            Ok(())
        })?;
        Ok(out)
    }
    pub fn mainline(&self, id: GameId) -> plybyte_core::Result<MainlineView<'_>> {
        self.cancel.check()?;
        let (start, words) = self.inner.borrowed_mainline(id)?;
        Ok(MainlineView { start, words })
    }
    /// Visit each alternative line in depth-first preorder, borrowing
    /// move words for the lifetime of this snapshot. The path itself is
    /// transient; copy it only when needed. No annotation decoding.
    /// A visitor error or cancellation stops traversal immediately.
    pub fn visit_variations<'a>(
        &'a self,
        id: GameId,
        mut visit: impl FnMut(&[u32], VariationView<'a>) -> plybyte_core::Result<()>,
    ) -> plybyte_core::Result<()> {
        self.inner
            .visit_borrowed_variations(id, self.cancel, |path, words| {
                visit(path, VariationView { words })?;
                self.cancel.check()
            })
    }
    pub fn game(&self, id: GameId) -> plybyte_core::Result<Game> {
        self.inner.game(id, self.cancel)
    }
    pub fn record(&self, id: GameId) -> plybyte_core::Result<PlayableRecord> {
        self.inner.playable_record(id, self.cancel)
    }
    #[cfg(feature = "research")]
    pub fn page(&self, q: &Query, p: &PageRequest) -> plybyte_core::Result<Page> {
        self.cancel.check()?;
        if p.after
            .as_ref()
            .is_some_and(|cursor| cursor.snapshot != self.id())
        {
            return Err(Error::StaleCursor);
        }
        self.inner.page(q, p, self.cancel)
    }
    /// Experimental shared record query; native mainline replay and
    /// metadata-only execution use the same typed expression model.
    pub fn shared_query_page(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
    ) -> plybyte_core::Result<chessdb::query::Page> {
        self.inner.shared_query_page(query, request, self.cancel)
    }
    /// Return observed execution counts for the shared native page.
    pub fn shared_query_page_measured(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
    ) -> plybyte_core::Result<chessdb_exec::query::MeasuredPage> {
        self.inner
            .shared_query_page_measured(query, request, self.cancel)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn shared_query_page_replay_control(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
    ) -> plybyte_core::Result<chessdb_exec::query::MeasuredPage> {
        self.inner
            .shared_query_page_replay_control(query, request, self.cancel)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn shared_query_page_ordered_screen(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
    ) -> plybyte_core::Result<chessdb_exec::query::MeasuredPage> {
        self.inner
            .shared_query_page_ordered_screen(query, request, self.cancel)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn shared_query_page_full_next(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
    ) -> plybyte_core::Result<chessdb_exec::query::MeasuredPage> {
        self.inner
            .shared_query_page_full_next(query, request, self.cancel)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn shared_query_page_compact_next(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
    ) -> plybyte_core::Result<chessdb_exec::query::MeasuredPage> {
        self.inner
            .shared_query_page_compact_next(query, request, self.cancel)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn shared_query_page_hybrid_screen(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
    ) -> plybyte_core::Result<chessdb_exec::query::MeasuredPage> {
        self.inner
            .shared_query_page_hybrid_screen(query, request, self.cancel)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn shared_query_page_adaptive_order(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
    ) -> plybyte_core::Result<chessdb_exec::query::MeasuredPage> {
        self.inner
            .shared_query_page_adaptive_order(query, request, self.cancel)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn shared_query_page_hybrid_native_replay_screen(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
    ) -> plybyte_core::Result<chessdb_exec::query::MeasuredPage> {
        self.inner
            .shared_query_page_hybrid_native_replay_screen(query, request, self.cancel)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn prepare_opening_hybrid_screen(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
        limits: chessdb::read::OpeningPreparationLimits,
    ) -> plybyte_core::Result<PreparedOpening> {
        let rows = self.inner.shared_prepare_opening_mode(
            query,
            target,
            PreparedOpening::row_limits(limits)?,
            self.cancel,
            true,
            false,
        )?;
        Ok(PreparedOpening::from_rows(rows, limits))
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn prepare_opening_hybrid_metadata_screen(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
        limits: chessdb::read::OpeningPreparationLimits,
    ) -> plybyte_core::Result<PreparedOpening> {
        let rows = self.inner.shared_prepare_opening_mode(
            query,
            target,
            PreparedOpening::row_limits(limits)?,
            self.cancel,
            true,
            true,
        )?;
        Ok(PreparedOpening::from_rows(rows, limits))
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn shared_opening_hybrid_screen(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
        request: &chessdb::query::PageRequest,
        output: chessdb_exec::query::ExplorerOutput,
    ) -> plybyte_core::Result<(chessdb_exec::query::ExplorerPage, bool, u64)> {
        self.inner
            .shared_opening_hybrid_screen(query, target, request, self.cancel, output)
    }
    /// Full exact first-mainline explorer statistics and a bounded stable
    /// ranked page over the same snapshot and metadata selection.
    pub fn shared_opening_page(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
        request: &chessdb::query::PageRequest,
    ) -> plybyte_core::Result<chessdb_exec::query::ExplorerPage> {
        self.inner
            .shared_opening_page(query, target, request, self.cancel)
    }
    /// Exact statistics, independent of sort order and page cursors.
    pub fn shared_opening_statistics(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
    ) -> plybyte_core::Result<chessdb::query::OpeningStatistics> {
        use chessdb::query as q;
        let selection = query.clone().with_sort(q::Sort::Id);
        if let Some(stats) =
            self.inner
                .try_native_root_statistics(&selection, target, self.cancel)?
        {
            return Ok(stats);
        }
        let req = q::PageRequest::new(1).map_err(crate::unified_api::shared_query_error)?;
        Ok(self
            .inner
            .shared_opening_output(
                &selection,
                target,
                &req,
                self.cancel,
                true,
                chessdb_exec::query::ExplorerOutput::Statistics,
            )?
            .0
            .into_statistics(&selection, target))
    }
    /// Exact opening membership without ranking or aggregate construction.
    pub fn shared_opening_count(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
    ) -> plybyte_core::Result<u64> {
        use chessdb::query as q;
        let selection = query.clone().with_sort(q::Sort::Id);
        if let Some(rows) = self.inner.try_native_opening_rows(
            &selection,
            target,
            &q::PageRequest::count_only(),
            self.cancel,
        )? {
            return rows.page.exact_total.ok_or_else(|| {
                crate::unified_api::shared_query_error(q::QueryError::Backend(
                    "missing native opening count",
                ))
            });
        }
        Ok(self
            .inner
            .shared_opening_output(
                &selection,
                target,
                &q::PageRequest::count_only(),
                self.cancel,
                true,
                chessdb_exec::query::ExplorerOutput::Rows,
            )?
            .0
            .total)
    }
    /// Exact query count, with no ranked IDs or witness allocation.
    pub fn shared_query_count(&self, query: &chessdb::query::Query) -> plybyte_core::Result<u64> {
        use chessdb::query as q;
        let selection = query.clone().with_sort(q::Sort::Id);
        self.shared_query_page(&selection, &q::PageRequest::count_only())?
            .exact_total
            .ok_or_else(|| {
                crate::unified_api::shared_query_error(q::QueryError::Backend(
                    "missing exact query count",
                ))
            })
    }
    /// Ranked rows only. Optional exact count is controlled by PageRequest.
    pub fn shared_opening_rows(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
        request: &chessdb::query::PageRequest,
    ) -> plybyte_core::Result<chessdb::query::OpeningRows> {
        if let Some(rows) =
            self.inner
                .try_native_opening_rows(query, target, request, self.cancel)?
        {
            return Ok(rows);
        }
        Ok(self
            .inner
            .shared_opening_output(
                query,
                target,
                request,
                self.cancel,
                true,
                chessdb_exec::query::ExplorerOutput::Rows,
            )?
            .0
            .into_rows())
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn shared_opening_page_replay_control(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
        request: &chessdb::query::PageRequest,
    ) -> plybyte_core::Result<chessdb_exec::query::ExplorerPage> {
        Ok(self
            .inner
            .shared_opening_page_mode(query, target, request, self.cancel, false)?
            .0)
    }
    /// Observed native execution path and candidate header count, not estimates.
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn shared_opening_page_measured(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
        request: &chessdb::query::PageRequest,
    ) -> plybyte_core::Result<(chessdb_exec::query::ExplorerPage, bool, u64)> {
        self.inner
            .shared_opening_page_mode(query, target, request, self.cancel, true)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn shared_opening_root_profile(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
    ) -> plybyte_core::Result<(chessdb_exec::query::ExplorerPage, [u64; 8])> {
        self.inner
            .shared_opening_root_profile(query, request, self.cancel)
    }
    /// Verify one record and return clause-attributed occurrence evidence.
    pub fn shared_record_witnesses(
        &self,
        id: GameId,
        query: &chessdb::query::Query,
    ) -> plybyte_core::Result<Option<Vec<chessdb::query::Witness>>> {
        self.inner.shared_record_witnesses(id, query, self.cancel)
    }
    /// Stream exact ordered occurrence witnesses across the snapshot using
    /// Extended Balanced complete-occurrence coverage when available and
    /// exact fallback for every uncovered position.
    pub fn visit_exact_witnesses(
        &self,
        query: &chessdb::query::Query,
        visit: impl FnMut(GameId, &[chessdb::query::Witness]) -> plybyte_core::Result<()>,
    ) -> plybyte_core::Result<()> {
        self.inner
            .shared_visit_exact_witnesses(query, self.cancel, visit)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn shared_record_witnesses_replay_control(
        &self,
        id: GameId,
        query: &chessdb::query::Query,
    ) -> plybyte_core::Result<Option<Vec<chessdb::query::Witness>>> {
        self.inner
            .shared_record_witnesses_replay_control(id, query, self.cancel)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn shared_record_witnesses_full_next(
        &self,
        id: GameId,
        query: &chessdb::query::Query,
    ) -> plybyte_core::Result<Option<Vec<chessdb::query::Witness>>> {
        self.inner
            .shared_record_witnesses_full_next(id, query, self.cancel)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn shared_visit_exact_witnesses_screen(
        &self,
        query: &chessdb::query::Query,
        mode: u8,
        visit: impl FnMut(GameId, &[chessdb::query::Witness]) -> plybyte_core::Result<()>,
    ) -> plybyte_core::Result<bool> {
        self.inner
            .shared_visit_exact_witnesses_screen(query, mode, self.cancel, visit)
    }
    /// Visit borrowed logical annotation evidence in this snapshot.
    /// This visits the stored record independently of search eligibility.
    /// A successful true completeness flag describes only the stored logical
    /// text/symbol inventory, including PGN-projected imported annotations.
    /// It does not assert original-source completeness or preservation.
    /// Missing native provenance cannot distinguish authored from imported
    /// or edited text; unsupported kinds and decode failures remain distinct.
    pub fn visit_shared_annotations(
        &self,
        id: GameId,
        demand: chessdb::annotation::Demand,
        visit: impl FnMut(chessdb::annotation::AnnotationRef<'_>) -> chessdb::query::Result<()>,
    ) -> plybyte_core::Result<bool> {
        self.inner
            .visit_shared_annotations(id, demand, visit, self.cancel)
    }
    pub fn shared_metadata_capabilities(&self) -> impl chessdb::query::Capabilities {
        crate::unified_api::NativeQueryCapabilities::page()
    }
    #[cfg(feature = "research")]
    pub fn aggregate(
        &self,
        q: &Query,
    ) -> plybyte_core::Result<BTreeMap<Option<MoveWord>, OpeningStats>> {
        self.inner.aggregate(q, self.cancel)
    }
    #[cfg(feature = "research")]
    pub fn explain(&self, q: &Query) -> plybyte_core::Result<serde_json::Value> {
        self.inner.explain_query(q, self.cancel)
    }
    pub fn visit(
        &self,
        visit: impl FnMut(PlayableRecord) -> plybyte_core::Result<()>,
    ) -> plybyte_core::Result<()> {
        self.inner.visit_records(self.cancel, visit)
    }
    /// Complete ordered advanced-search membership and occurrence stream.
    /// The native planner chooses pruning automatically.
    #[cfg(feature = "research")]
    pub fn fragment(
        &self,
        q: &FragmentQuery,
        filter: &Filter,
        metadata: &Criteria,
        occurrences: Occurrences,
        visit: impl FnMut(GameId, Vec<Hit>) -> plybyte_core::Result<()>,
    ) -> plybyte_core::Result<u64> {
        let f = CompiledFragment::new(q.clone())?;
        let m = CompiledMetadata::new(metadata.clone())?;
        Ok(self
            .inner
            .fragment_visit_auto(&f, filter, &m, occurrences, None, self.cancel, false, visit)?
            .matches)
    }
    #[cfg(feature = "research")]
    pub fn pattern(
        &self,
        q: &Pattern,
        scope: Scope,
        occurrences: Occurrences,
        visit: impl FnMut(GameId, Vec<Hit>) -> plybyte_core::Result<()>,
    ) -> plybyte_core::Result<u64> {
        let high = self.inner.high_water()?;
        if high == 0 {
            q.validate()?;
            return Ok(0);
        }
        Ok(self
            .inner
            .pattern_visit_auto(
                q,
                scope,
                occurrences,
                (GameId(1), GameId(high)),
                false,
                self.cancel,
                visit,
            )?
            .matches)
    }
    /// ID-order advanced pages. Count-free requests stop at one lookahead
    /// match; subsequent pages seek past the last returned game ID.
    #[cfg(feature = "research")]
    pub fn fragment_page(
        &self,
        q: &FragmentQuery,
        filter: &Filter,
        metadata: &Criteria,
        occurrences: Occurrences,
        p: &PageRequest,
    ) -> plybyte_core::Result<Page> {
        Ok(self
            .fragment_page_impl(q, filter, metadata, occurrences, p, false)?
            .0)
    }
    /// Actual execution counters and optional stage timing for this page.
    /// Timed application benchmarks should use the uninstrumented API.
    #[cfg(feature = "research")]
    pub fn fragment_page_explained(
        &self,
        q: &FragmentQuery,
        filter: &Filter,
        metadata: &Criteria,
        occurrences: Occurrences,
        p: &PageRequest,
    ) -> plybyte_core::Result<(Page, FragmentDiagnostics)> {
        self.fragment_page_impl(q, filter, metadata, occurrences, p, true)
    }
    #[cfg(feature = "research")]
    fn fragment_page_impl(
        &self,
        q: &FragmentQuery,
        filter: &Filter,
        metadata: &Criteria,
        occurrences: Occurrences,
        p: &PageRequest,
        profile: bool,
    ) -> plybyte_core::Result<(Page, FragmentDiagnostics)> {
        use sha2::{Digest, Sha256};
        self.cancel.check()?;
        if p.limit == 0 || p.limit > 10000 {
            return Err(Error::Invalid("page limit".into()));
        }
        let f = CompiledFragment::new(q.clone())?;
        let m = CompiledMetadata::new(metadata.clone())?;
        if metadata.scope == plybyte_core::records::Eligibility::GuidingTexts {
            return Err(Error::Unsupported("guiding text import not implemented"));
        }
        let binding =
            Sha256::digest(format!("{q:?}|{filter:?}|{metadata:?}|{occurrences:?}").as_bytes());
        // Preview cursor v2 stores last game ID, not a replay-from-start offset.
        let mut prefix = b"FRAGPAGE2".to_vec();
        prefix.extend(binding);
        let after = if let Some(c) = &p.after {
            if c.snapshot != self.id()
                || c.opaque.len() != prefix.len() + 8
                || !c.opaque.starts_with(&prefix)
            {
                return Err(Error::StaleCursor);
            }
            u64::from_le_bytes(c.opaque[prefix.len()..].try_into().unwrap())
        } else {
            0
        };
        let high = self.inner.high_water()?;
        if after > high {
            return Err(Error::StaleCursor);
        }
        let mut rows = Vec::with_capacity(p.limit as usize);
        let mut total = 0u64;
        let mut more = false;
        let mut last = after;
        let mut found_after = after == 0;
        // Counted pages still count the entire matching snapshot. Count-free
        // pages visit only the ID range after the cursor. A valid cursor is
        // bound to this exact immutable generation and predicate.
        let range = if p.exact_total {
            None
        } else if after < high {
            Some((GameId(after + 1), GameId(high)))
        } else {
            None
        };
        let d = if !p.exact_total && after != 0 && after == high {
            FragmentDiagnostics::default()
        } else {
            self.inner.fragment_visit_auto_until(
                &f,
                filter,
                &m,
                occurrences,
                range,
                self.cancel,
                profile,
                p.exact_total,
                |id, hits| {
                    total += 1;
                    if id.0 == after {
                        found_after = true;
                    }
                    if id.0 <= after {
                        return Ok(true);
                    }
                    if rows.len() < p.limit as usize {
                        last = id.0;
                        rows.push(Row {
                            header: self.header(id)?,
                            hits,
                        });
                        Ok(true)
                    } else {
                        more = true;
                        Ok(p.exact_total)
                    }
                },
            )?
        };
        self.cancel.check()?;
        if p.exact_total && !found_after {
            return Err(Error::StaleCursor);
        }
        let next = more.then(|| {
            prefix.extend(last.to_le_bytes());
            Cursor {
                snapshot: self.id(),
                opaque: prefix,
            }
        });
        Ok((
            Page {
                rows,
                next,
                exact_total: p.exact_total.then_some(total),
            },
            d,
        ))
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn research_hybrid_memberships(
        &self,
        target: &Start,
    ) -> plybyte_core::Result<Option<Vec<GameId>>> {
        self.inner.research_hybrid_memberships(target, self.cancel)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn research_hybrid_hot_count(&self) -> plybyte_core::Result<usize> {
        self.inner.research_hybrid_hot_count()
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn verify_research_hybrid(&self) -> plybyte_core::Result<usize> {
        self.inner.verify_research_hybrid(self.cancel)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn verify_research_summary(&self) -> plybyte_core::Result<usize> {
        self.inner.verify_research_summary(self.cancel)
    }
    #[doc(hidden)]
    #[cfg(feature = "research")]
    pub fn verify_research_metadata(&self) -> plybyte_core::Result<usize> {
        self.inner.verify_research_metadata(self.cancel)
    }
    pub fn verify(&self) -> plybyte_core::Result<usize> {
        self.inner.verify(self.cancel)
    }
    pub fn table_bytes(&self) -> plybyte_core::Result<BTreeMap<&'static str, u64>> {
        self.inner.physical_table_bytes()
    }
    pub fn export_records(&self, mut out: impl Write) -> plybyte_core::Result<()> {
        self.visit(|r| {
            serde_json::to_writer(&mut out, &r).map_err(io)?;
            out.write_all(b"\n").map_err(io)
        })
    }
    /// Strict PGN export. Native-only record facts and entity IDs cannot
    /// always be represented; use export_records for lossless interchange.
    pub fn export_pgn(&self, mut out: impl Write) -> plybyte_core::Result<()> {
        self.visit(|r| {
            if r.attributes != records::RecordAttributes::authored(&r.game)? {
                return Err(Error::Unsupported(
                    "native record facts require canonical export",
                ));
            }
            pgn::write_pgn(&r.game, &mut out, self.cancel)
        })
    }
}

pub use crate::unified_api::NativeHeaderRef;
impl chessdb::query::QueryPages for ReadSnapshot<'_> {
    fn capabilities(&self) -> impl chessdb::query::Capabilities + '_ {
        crate::unified_api::NativeQueryCapabilities::page()
    }
    fn page(
        &self,
        query: &chessdb::query::Query,
        request: &chessdb::query::PageRequest,
        cancel: chessdb::query::Cancellation<'_>,
    ) -> plybyte_core::Result<chessdb::query::Page> {
        struct Scoped<'a> {
            native: &'a Cancel,
            query: chessdb::query::Cancellation<'a>,
        }
        impl crate::QueryCancel for Scoped<'_> {
            fn check(&self) -> plybyte_core::Result<()> {
                self.native.check()?;
                self.query
                    .check()
                    .map_err(crate::unified_api::shared_query_error)
            }
            fn native(&self) -> Option<&Cancel> {
                Some(self.native)
            }
        }
        let scoped = Scoped {
            native: self.cancel,
            query: cancel,
        };
        Ok(self
            .inner
            .execute_query_page(query, request, &scoped, true, true)?
            .0
            .page)
    }
}
impl chessdb::query::QueryWitnesses for ReadSnapshot<'_> {
    fn witness_capabilities(&self) -> impl chessdb::query::Capabilities + '_ {
        crate::unified_api::NativeQueryCapabilities::witnesses()
    }
    fn record_witnesses(
        &self,
        id: GameId,
        query: &chessdb::query::Query,
        cancel: chessdb::query::Cancellation<'_>,
    ) -> plybyte_core::Result<Option<Vec<chessdb::query::Witness>>> {
        let cancelled = || self.cancel.check().is_err() || cancel.check().is_err();
        self.inner.shared_record_witnesses_mode(
            id,
            query,
            &chessdb::query::Cancellation(Some(&cancelled)),
            true,
        )
    }
}
impl chessdb::BorrowedHeader for ReadSnapshot<'_> {
    type Header<'a>
        = NativeHeaderRef<'a>
    where
        Self: 'a;
    fn borrowed_header(&self, id: GameId) -> plybyte_core::Result<Self::Header<'_>> {
        self.cancel.check()?;
        self.inner.borrowed_header(id)
    }
}
impl chessdb::MainlineView for MainlineView<'_> {
    fn start(&self) -> plybyte_core::Result<gigachess::Board> {
        self.start.board()
    }
    fn moves(&self) -> chessdb::VariationLine<'_> {
        chessdb::VariationLine::from_le_bytes(self.words).expect("validated native move words")
    }
}
impl chessdb::BorrowedMainline for ReadSnapshot<'_> {
    type Scratch = ();
    type Mainline<'a>
        = MainlineView<'a>
    where
        Self: 'a;
    fn borrowed_mainline<'a>(
        &'a self,
        id: GameId,
        _: &'a mut (),
    ) -> plybyte_core::Result<Self::Mainline<'a>> {
        self.mainline(id)
    }
}
impl chessdb::BorrowedVariations for ReadSnapshot<'_> {
    type Scratch = ();
    fn visit_variations<V>(
        &self,
        id: chessdb::GameId,
        _: &mut (),
        mut visit: impl FnMut(&[u32], chessdb::VariationLine<'_>) -> std::result::Result<(), V>,
    ) -> std::result::Result<(), chessdb::read::VisitError<Self::Error, V>> {
        use chessdb::read::VisitError;
        self.inner
            .visit_borrowed_variations_typed(GameId(id.0), self.cancel, |path, words| {
                let view = chessdb::VariationLine::from_le_bytes(words).map_err(|_| {
                    VisitError::Driver(Error::Corrupt("odd shared variation words".into()))
                })?;
                visit(path, view).map_err(VisitError::Visitor)?;
                self.cancel.check().map_err(VisitError::Driver)
            })
    }
}

/// Typed opening options. Creation is intentionally a separate operation.
#[derive(Clone, Copy, Debug, Default)]
pub struct OpenOptions {
    pub native: NativeOptions,
    pub read_only: bool,
}

/// Opens an existing PlyByte database through the common driver boundary.
#[derive(Clone, Copy, Debug, Default)]
pub struct DatabaseFactory;
impl chessdb::read::DatabaseDriver for DatabaseFactory {
    type Source = std::path::PathBuf;
    type Options = OpenOptions;
    type Database = NativeDatabase;

    fn descriptor(&self) -> chessdb::read::DriverDescriptor {
        chessdb::read::DriverDescriptor::new("io.github.forceply.plybyte", "PlyByte")
    }

    fn open(
        &self,
        source: Self::Source,
        options: Self::Options,
        cancel: &Cancel,
    ) -> plybyte_core::Result<NativeDatabase> {
        cancel.check()?;
        let db = if options.read_only {
            NativeDatabase::open_read_only(&source, options.native)?
        } else {
            NativeDatabase::open(&source, options.native)?
        };
        cancel.check()?;
        Ok(db)
    }
}

impl chessdb::read::Database for NativeDatabase {
    type Error = Error;
    type Session<'a> = ReadSnapshot<'a>;
    fn write_profiles(&self) -> &[chessdb::profile::SupportedProfile] {
        use chessdb::profile::{Profile as P, SupportedProfile as S};
        const PROFILES: &[S] = &[
            S::experimental(P::DurableBatchWriter),
            S::experimental(P::IdempotentBatchWriter),
        ];
        if self.inner.handle_configuration().0 {
            &[]
        } else {
            PROFILES
        }
    }
    fn read<T>(
        &self,
        cancel: &Cancel,
        operation: impl FnOnce(&Self::Session<'_>) -> plybyte_core::Result<T>,
    ) -> plybyte_core::Result<T> {
        NativeDatabase::read(self, cancel, operation)
    }
}

impl chessdb::read::Session for ReadSnapshot<'_> {
    type Error = Error;
    fn profiles(&self) -> &[chessdb::profile::SupportedProfile] {
        use chessdb::profile::{Profile as P, SupportedProfile as S};
        const PROFILES: &[S] = &[
            S::experimental(P::RecordBrowse),
            S::experimental(P::RecordRead),
            S::experimental(P::HeaderProjection),
            S::experimental(P::QueryPages),
            S::experimental(P::QueryWitnesses),
            S::experimental(P::QueryCount),
            S::experimental(P::OpeningStatistics),
            S::experimental(P::OpeningRows),
            S::experimental(P::OpeningCount),
            S::experimental(P::PreparedOpeningExplorer),
            S::experimental(P::RecordStream),
            S::experimental(P::BorrowedHeader),
            S::experimental(P::BorrowedMainline),
            S::experimental(P::BorrowedVariations),
        ];
        PROFILES
    }
    fn driver(&self) -> chessdb::read::DriverDescriptor {
        chessdb::read::DriverDescriptor::new("io.github.forceply.plybyte", "PlyByte")
    }
    fn snapshot(&self) -> Snapshot {
        self.id()
    }
    fn consistency(&self) -> chessdb::read::Consistency {
        chessdb::read::Consistency::Transactional
    }
}
impl chessdb::read::RecordBrowse for ReadSnapshot<'_> {
    fn supports_browse_count(&self, scope: chessdb::query::Eligibility) -> bool {
        self.supports_eligibility(scope)
    }
    fn supports_eligibility(&self, scope: chessdb::query::Eligibility) -> bool {
        chessdb::query::Capabilities::eligibility(&self.shared_metadata_capabilities(), scope)
    }
    fn browse(
        &self,
        scope: chessdb::query::Eligibility,
        request: &chessdb::query::PageRequest,
    ) -> plybyte_core::Result<chessdb::query::Page> {
        self.shared_query_page(
            &chessdb::query::Query::new(chessdb::query::Expr::True).with_eligibility(scope),
            request,
        )
    }
}
impl chessdb::read::RecordRead for ReadSnapshot<'_> {
    type Scratch = ();
    type Coverage = chessdb::read::StoredLogicalCoverage;
    fn read_record(
        &self,
        id: GameId,
        _: &mut (),
    ) -> plybyte_core::Result<chessdb::read::ReadRecord<Self::Coverage>> {
        Ok(chessdb::read::ReadRecord {
            record: self.record(id)?,
            coverage: chessdb::read::StoredLogicalCoverage,
            state: chessdb::lifecycle::RecordState::Active,
        })
    }
}

impl chessdb::read::SearchCount for ReadSnapshot<'_> {
    fn query_count(&self, query: &chessdb::query::Query) -> plybyte_core::Result<u64> {
        self.shared_query_count(query)
    }
}

impl chessdb::read::OpeningStatistics for ReadSnapshot<'_> {
    fn opening_statistics(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
    ) -> plybyte_core::Result<chessdb::query::OpeningStatistics> {
        self.shared_opening_statistics(query, target)
    }
}
impl chessdb::read::OpeningRows for ReadSnapshot<'_> {
    fn opening_rows(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
        request: &chessdb::query::PageRequest,
    ) -> plybyte_core::Result<chessdb::query::OpeningRows> {
        self.shared_opening_rows(query, target, request)
    }
}
impl chessdb::read::OpeningCount for ReadSnapshot<'_> {
    fn opening_count(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
    ) -> plybyte_core::Result<u64> {
        self.shared_opening_count(query, target)
    }
}

type PreparedContinuation = (Option<u16>, chessdb::query::ExplorerStats);

/// Owned, transactional snapshot-bound prepared opening dataset for [`NativeDatabase`].
///
/// Survives across [`chessdb::read::Database::read`] scopes on the same committed
/// generation and fails closed with [`chessdb::query::QueryError::StaleCursor`]
/// after any committing mutation advances the generation. Successful continuation
/// statistics may be memoized within the supplied retained/working byte limits.
#[derive(Clone, Debug)]
pub struct PreparedOpening {
    rows: chessdb_exec::query::PreparedOpeningRows,
    // Optional memo of a successful authoritative aggregate for this exact
    // immutable snapshot. Keep only continuation counters (no duplicated
    // selection or metadata), and never cache errors or partial results.
    cached_statistics: OnceLock<Vec<PreparedContinuation>>,
    cache_budget: usize,
}

impl PreparedOpening {
    const MAX_CACHE_BYTES: usize = 64 * 1024;

    fn overhead() -> usize {
        std::mem::size_of::<Self>()
            .saturating_sub(std::mem::size_of::<chessdb_exec::query::PreparedOpeningRows>())
    }

    fn row_limits(
        limits: chessdb::read::OpeningPreparationLimits,
    ) -> plybyte_core::Result<chessdb::read::OpeningPreparationLimits> {
        let overhead = Self::overhead();
        Ok(chessdb::read::OpeningPreparationLimits {
            max_retained_bytes: limits
                .max_retained_bytes
                .checked_sub(overhead)
                .ok_or(Error::ResourceLimit)?,
            max_working_bytes: limits
                .max_working_bytes
                .checked_sub(overhead)
                .ok_or(Error::ResourceLimit)?,
            max_matches: limits.max_matches,
        })
    }

    fn from_rows(
        rows: chessdb_exec::query::PreparedOpeningRows,
        limits: chessdb::read::OpeningPreparationLimits,
    ) -> Self {
        use chessdb::read::PreparedOpening as _;
        let owned = rows.retained_bytes() + Self::overhead();
        let cache_budget = limits
            .max_retained_bytes
            .min(limits.max_working_bytes)
            .saturating_sub(owned)
            .min(Self::MAX_CACHE_BYTES);
        Self {
            rows,
            cached_statistics: OnceLock::new(),
            cache_budget,
        }
    }

    fn cached_bytes(&self) -> usize {
        self.cached_statistics.get().map_or(0, |cells| {
            cells.capacity() * std::mem::size_of::<PreparedContinuation>()
        })
    }

    fn maybe_cache(&self, stats: &chessdb::query::OpeningStatistics) {
        if self.cached_statistics.get().is_some() {
            return;
        }
        let len = stats.continuations.len();
        let cell_size = std::mem::size_of::<PreparedContinuation>();
        if len > self.cache_budget / cell_size {
            return;
        }
        let mut cells = Vec::new();
        if cells.try_reserve_exact(len).is_err() || cells.capacity() > self.cache_budget / cell_size
        {
            return;
        }
        cells.extend(
            stats
                .continuations
                .iter()
                .map(|(key, stats)| (*key, stats.clone())),
        );
        // Concurrent readers may compute the same immutable result. Only one
        // bounded vector is retained; losing initializers discard their copy.
        let _ = self.cached_statistics.set(cells);
    }
}

impl chessdb::read::PreparedOpening for PreparedOpening {
    fn snapshot(&self) -> Snapshot {
        self.rows.snapshot()
    }
    fn selection(&self) -> &chessdb::query::Query {
        self.rows.selection()
    }
    fn target(&self) -> &chessdb::query::ExactPosition {
        self.rows.target()
    }
    fn retained_bytes(&self) -> usize {
        self.rows.retained_bytes() + Self::overhead() + self.cached_bytes()
    }
}

impl chessdb::read::PreparedOpeningExplorer for ReadSnapshot<'_> {
    type Prepared = PreparedOpening;

    fn prepare_opening(
        &self,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
        limits: chessdb::read::OpeningPreparationLimits,
    ) -> plybyte_core::Result<Self::Prepared> {
        let rows = self.inner.shared_prepare_opening(
            query,
            target,
            PreparedOpening::row_limits(limits)?,
            self.cancel,
        )?;
        Ok(PreparedOpening::from_rows(rows, limits))
    }

    fn prepared_opening_count(&self, prepared: &Self::Prepared) -> plybyte_core::Result<u64> {
        let stopped = || self.cancel.check().is_err();
        prepared
            .rows
            .count(self.id(), chessdb::query::Cancellation(Some(&stopped)))
            .map_err(crate::unified_api::shared_query_error)
    }

    fn prepared_opening_statistics(
        &self,
        prepared: &Self::Prepared,
    ) -> plybyte_core::Result<chessdb::query::OpeningStatistics> {
        use chessdb::read::PreparedOpening as _;
        self.cancel.check()?;
        prepared
            .rows
            .validate_snapshot(self.id())
            .map_err(crate::unified_api::shared_query_error)?;
        if let Some(cells) = prepared.cached_statistics.get() {
            let stats = chessdb::query::OpeningStatistics {
                snapshot: self.id(),
                selection: prepared.selection().clone(),
                target: prepared.target().clone(),
                continuations: cells.iter().cloned().collect(),
                total: prepared.rows.rows_slice().len() as u64,
            };
            self.cancel.check()?;
            return Ok(stats);
        }
        let stats = self
            .inner
            .shared_prepared_statistics(&prepared.rows, self.cancel)?;
        self.cancel.check()?;
        prepared.maybe_cache(&stats);
        self.cancel.check()?;
        Ok(stats)
    }

    fn prepared_opening_rows(
        &self,
        prepared: &Self::Prepared,
        query: &chessdb::query::Query,
        target: &chessdb::query::ExactPosition,
        request: &chessdb::query::PageRequest,
    ) -> plybyte_core::Result<chessdb::query::OpeningRows> {
        self.inner
            .shared_prepared_rows(&prepared.rows, query, target, request, self.cancel)
    }
}

impl chessdb::read::RecordStream for ReadSnapshot<'_> {
    type Coverage = chessdb::read::StoredLogicalCoverage;
    fn stream_records<V>(
        &self,
        scope: chessdb::query::Eligibility,
        visit: impl FnMut(chessdb::read::ReadRecord<Self::Coverage>) -> std::result::Result<(), V>,
    ) -> std::result::Result<
        chessdb::read::RecordCatalogue,
        chessdb::read::VisitError<Self::Error, V>,
    > {
        self.inner.stream_records(scope, self.cancel, visit)
    }
}
impl chessdb::write::DurableBatchWriter for NativeDatabase {
    fn max_batch_size(&self) -> Option<std::num::NonZeroUsize> {
        let (read_only, _, _) = self.inner.handle_configuration();
        if read_only {
            None
        } else {
            std::num::NonZeroUsize::new(crate::unified_api::MAX_BATCH)
        }
    }
    fn commit_batch(
        &self,
        expected: Snapshot,
        mutations: Vec<Mutation>,
        cancel: &Cancel,
    ) -> plybyte_core::Result<CommitReceipt> {
        let (snapshot, inserted) = self.commit(expected, mutations, cancel)?;
        Ok(CommitReceipt { snapshot, inserted })
    }
}
impl chessdb::write::IdempotentBatchWriter for NativeDatabase {
    fn commit_idempotent(
        &self,
        expected: Snapshot,
        key: MutationKey,
        mutations: Vec<Mutation>,
        cancel: &Cancel,
    ) -> plybyte_core::Result<CommitReceipt> {
        NativeDatabase::commit_idempotent(self, expected, key, mutations, cancel)
    }
}

impl chessdb::header::HeaderReader for ReadSnapshot<'_> {
    fn field_origin(&self, field: chessdb::query::Field) -> Option<chessdb::header::Origin> {
        chessdb::query::Capabilities::field(&self.shared_metadata_capabilities(), field)
            .then_some(chessdb::header::Origin::Indexed)
    }
    fn max_header_batch(&self) -> std::num::NonZeroUsize {
        std::num::NonZeroUsize::new(10_000).unwrap()
    }
    fn visit_headers<V: chessdb::header::Visitor>(
        &self,
        request: chessdb::header::Request<'_>,
        visitor: &mut V,
    ) -> std::result::Result<(), chessdb::read::VisitError<Self::Error, V::Error>> {
        use chessdb::read::VisitError;
        self.cancel.check().map_err(VisitError::Driver)?;
        request.validate(self).map_err(VisitError::Request)?;
        self.inner
            .visit_shared_headers(request.ids, request.fields, self.cancel, visitor)
    }
}
