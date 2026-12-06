# Maintainer-only LMDB binding regeneration

Run from repository root with libclang installed:
```sh
cargo run --manifest-path tools/lmdb-bindings/Cargo.toml -- vendor/lmdb-master3-sys/lmdb/libraries/liblmdb/lmdb.h /tmp/lmdb-generated.rs
```
Compare the output against the checked-in bindings. Express the platform-specific MDB_FMT_Z, MDB_SIZE_MAX and enum representation using target-aware Rust declarations. Do not copy output blindly: run the native ABI probe on all supported platforms. This tool is intentionally outside the production workspace and package archives.
