# Design

The original official LMDB sources and source-hash manifest are already
retained under benchmarks/lmdb-qualification. P6 builds three independent
native binaries from verified copies: original, checksum marker correction,
and the complete ordered reliability patch series. Patches are applied
with git apply --check, in order, in disposable directories. No private
database marker, layout or lock structure is introduced.

The marker correction matches fresh-environment initialization: preserve the
checksum byte count at the end of page zero; compact traversal recalculates
non-meta page and overflow checksums. The independent alignment patch derives
mapping granularity from the actual OS, aligns the mapped offset down, writes
only the requested logical bytes, unmaps the actual base, and propagates map
failure. Windows and macOS require separate qualification; buffered/direct
copy constraints may produce additional failures. Buffered remapped
copy output avoids direct-I/O alignment constraints on malloc-backed overflow
buffers; path-based copy now has a separate sync/error propagation candidate
(0005). File descriptor copies remain caller-owned and pipe-compatible.
Actual power-loss and atomic publication still require separate tests.
The sixth patch releases the top-level remapped read transaction cache
when admission fails; nested transactions borrow their parent cache.
The fourth patch makes overflow ownership explicit so the writer frees
allocated buffers, but never borrowed mmap tails. Windows remap chunks
are incompatible with 1 KiB pages; preserve that unsupported configuration
as an explicit negative test rather than claiming universal portability.

Do not treat a native open without a callback as an integrity check. Require
the correct explicitly selected algorithm and byte count before accessing or
modifying a checksummed environment. Do not change native callback policy
without separate compatibility review.

The Rust prototype is isolated with its own Cargo lock, using the same
official sys package as the vendor Heed3 wrapper. It accepts only private
checksum-free fixtures and intentionally serializes writable transactions
on one owner thread. The separate bounded shared read-only owner opens
and commits a DBI before sharing and creates independent thread-bound
NOTLS transactions. Both wrappers quarantine forgotten native transactions
rather than closing a live environment. Read values borrow the transaction, cursor results borrow the cursor,
and uncommitted transactions abort on drop. Only the bounded shared read-only owner has a narrowly scoped unsafe
Send/Sync implementation; transactions are !Send and !Sync. Independent
audit, encrypted/remapped access, and general production safety remain
unqualified. Compare typed Heed3, byte-oriented Heed3 and direct
access in rotating paired order with identical keys and validated records.

Use synthetic public fixtures in CI, then existing registered chess corpora
and exact workloads to decide adoption. No global compiler flags, unsafe
durability modes, production dependency changes or external publication.
