# Experimental private supplemental metadata codec

Baseline de40562c8e038ad6a9fdad31a61038ad6275369e; candidate
164b455f751750ed97b10a6df17345d17cc6e449. Both use pinned ChessDB
e129543eaa1038871066cfd609203b9af9990a0f. Native LMDB 1.0.3 and
4 KiB defaults unchanged. New supplemented row version 3 has explicit
scalar state codes, counts/precision, rating identities and values,
source-scoped provenance and text-error field codes. Golden scalar
payload 8 bytes. No public serde on new supplemental payloads. Existing
legacy prefix unchanged; row versions 1/2 retain the old decode paths.
P0LAB08 identifies the experiment, P0LAB07 remains readable. Old
extended rows and mutation digest still depend on public serde and
require separate remediation before a common repin. Not production-ready.

26 native library tests and 12 canonical integration tests pass on
Rust 1.88. Golden bytes, every truncated prefix of scalar/rich payload,
trailing data, full rating range, modulo count, provenance ID zero
and original snapshot, and old physical bytes are checked. Existing
baseline dead-code warning remains; strict workspace qualification
has not been completed.

## Real native database diagnostic

Same generated logical records in all arms, direct moves2 (no PGN).
5,000 records each, Reference preset, bare, scalar-only and rich
supplemented (one additional rating and source-context evidence).
This does not exercise the non-legacy extended arm. Exact full-record
comparison and native verify before timing every process. Twelve
known name matches; first 10 rows with exact total and count-only
independently checked. Native owned retrieval of all 5,000 rows.
A/A2 same executable/fixture; B new codec/new fixture; B-old new
executable/old fixture. Rust1.97.1 release, CPU3, 15 randomized
blocks/cell, median of six iterations after one warmup, paired
bootstrap intervals. All six fixture file hashes preserved. Baseline
and candidate per-table page receipts and raw data retained.

Record-facts allocated page bytes:
- Bare 229376 -> 229376 (unchanged).
- Scalar 688128 -> 364544 (-47.02%).
- Rich supplemented 1589248 -> 1093632 (-31.19%).
All other listed tables identical. Build times single samples only.
Paired median latency change:
- Bare retrieve +1.89% [0.9866,1.0274], page -9.26%, count -4.90%.
- Scalar retrieve -6.01%, page -6.83%, count -6.03%.
- Rich retrieve -9.80% [0.8070,1.0123], page -6.99%, count -6.81%.
Seven intervals wholly below baseline. B-old is a compatibility and
code-layout control, not a replacement for wider paired measurements.
A/A rich page itself has a negative interval, and bare query timing
changes even though its row representation is unchanged. No unique
causal attribution of all timing improvements. No confirmed universal
performance equivalence. Native large-corpus, cold/warm, allocator,
actual imports, mutations, cross-platform and tail integrity gates remain.

Reproduce by recovering exact source revisions and copying probe.rs
into crates/plybyte-native/examples/supplement_codec_probe.rs in both
isolated worktrees. Build cargo +1.97.1 build --release --locked -p
plybyte-native --example supplement_codec_probe, separate target
directories. Save binaries A and B. Each creates three fixtures:
./A create A-scalar.pb scalar 5000, etc. Run pair.py. File SHA256
receipts refer to original fixture identities, which include native
transaction bytes. Do not publish test databases or reuse those hashes
as expected hashes of regenerated databases.
