# PlyByte — native chess database developer preview

PlyByte is an experimental native chess database with transactional editing,
Reference and Personal profiles, canonical PGN/JSONL transfer, and advanced
position and record search. This distribution exposes the provisional JSON
preview transport, not every typed Rust predicate.

Python: import plybyte; call preview_execute(path, JSON request).
JavaScript: require("plybyte"); call previewExecuteLossless(path, request)
in the assembled package. The raw JSON-string method is also retained.
Use the lossless interface for arbitrary 64-bit IDs and generations.

Official LMDB 1.0.3, 4 KiB pages. No production database-format or API
stability guarantee in this pre-1.0 preview. Keep canonical exports and
verified backups. See https://github.com/forceply/plybyte for qualified
capabilities and current limitations. Original native annotation coverage
must not be inferred from imported stored logical text and symbols.
