# Qualify upstream-compatible LMDB reliability and specialized access

## Why
P0 qualified LMDB 1.0.3 for the native preview, but native checksummed compact
copies lose the checksum-size marker and some remapped ordinary backups fail.
Determine whether narrow independently removable reliability corrections and
direct Rust access can improve the selected engine without a private format.

## Scope
Pin original official sources; maintain reviewable patch arms; qualify file,
lock, API and ABI compatibility, integrity, durable transactions and recovery.
Compare unchanged Heed3, optimized byte-oriented Heed3 and a specialized safe
Rust abstraction against the same native engine and layout. Keep all arms
outside the production workspace and require measured end-to-end benefit and
owner approval before changing dependencies. No external upstream submission.
