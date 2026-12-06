# PlyByte

A native Rust chess database engine for durable editable databases and large reference collections. Uses GigaChess, direct binary moves2 records and official LMDB 1.0.3 through Heed3, with 4 KiB pages.

**0.2.0 developer preview candidate — not yet published.** The Rust API, language bindings and physical database format are experimental. Preserve canonical JSONL backups and verified native compacted copies.

- Transactional record editing, durable batch import progress and idempotent mutation receipts.
- Exact and advanced fragment search, variation-aware matching, metadata filters and optional position indexes.
- Automatic query planning, bounded count-free pagination and exact opening statistics with explicit cache selection.
- Borrowed mainline/variation access and ordered header retrieval.
- Rust library and CLI, Python and Node bindings; qualification targets Linux, macOS and Windows, x64 and ARM64.

## Developer preview

Read [native API and operating limits](docs/native-developer-preview.md), [practical comparison](docs/practical-native-02-comparison.md), [migration guidance](docs/experimental-native-migration.md) and [publication runbook](release/README.md). Use a Git revision or verified rehearsal artifact until publication is authorized. Windows requires a single owning public native handle per live database; no mixed live native runtimes. Frequency-selected opening acceleration and shared CBVault API convergence remain experimental and are excluded from this preview.

## License

MIT for PlyByte source, with third-party native code under its own licenses. See [LICENSE](LICENSE), [provenance](vendor/PROVENANCE.md) and distribution notices.
