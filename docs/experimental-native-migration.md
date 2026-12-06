# Experimental native compatibility and migration policy

No permanent format freeze or production migration is authorized. The
qualified 0.1.0 preview remains f3b60721e205c79c06a03563a09ba67d297d1cfd.
The consolidated 0.2 candidate retains the same authoritative record,
GameId, source identity, index and native 4 KiB architecture. Optional
generation-sealed caches and receipt metadata are additive. Older
binaries cannot interpret every new API or maintain newer policy
metadata. Never mix independent binary versions against a live database.

For a compatible upgrade, stop and close every native handle. Preserve a
verified native compacted copy and canonical JSONL backup before switching
binaries. Open the copy with the intended new pinned binary, verify its
format/runtime capabilities, generation, complete records, search and
opening results. Test an ordinary durable mutation on the copy and
reverify. Keep the original image unchanged for rollback. Use explicit
index maintenance only if acceleration coverage needs to change. This
does not require reimporting the entire database merely to add optional
indexes. Publish a replacement only when all application handles are
closed and its source generation is still current. The qualified
developer preview's automatic migration of unknown future format
revisions is deliberately unsupported.

For a future incompatible format, prefer a separately prepared native
migration that preserves source identity and IDs if explicitly
implemented and verified. Otherwise stream canonical JSONL into a new
database, verify complete logical content and rebuild requested indexes.
Logical export/import is not a preservation guarantee for source
identity, allocated IDs, old cursors, receipt metadata or acceleration
state. Do not silently remap persisted application references.

Evidence: sequential legacy writer and receipt recovery passed on all six
platforms in 47592645959 (legacy jobs) and the corrected qualification
47592843895. In-place live multiprocess access is not qualified on
Windows; the public 0.2 ownership guard rejects competing handles.
Neither the old writer controls nor the native compact-copy path
establish a general rollback guarantee for future experimental formats.
