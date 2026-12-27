# plybyte-lmdb-sys

Internal bindings for the pinned official LMDB 1.0.3 source, derived from `lmdb-master3-sys`.

## PlyByte distribution and native symbol isolation

This crate compiles pinned official LMDB 1.0.3 C sources (`d4dc8e21ddbcb0c3d6a53b3c19c87559fad2b402`) with all externally visible LMDB-defined functions and global data deterministically namespaced using the `pg_` prefix (`pg_mdb_env_open`, `pg_mdb_version`, `pg_mdb_midl_*`, `pg_mdb_mod*`, and Windows `pg_mdb_tls_cbp`) via `pg_mdb_namespace.h` in `build.rs`. The vendored upstream files under `lmdb/libraries/liblmdb/` remain byte-identical to upstream 1.0.3. Standard C and system-library symbols are untouched.

Cargo `links` identity is `pg_mdb` (with metadata `symbol_prefix = "pg_"`), allowing PlyByte to coexist safely in the same Rust binary alongside independent LMDB implementations—both those declaring `links = "lmdb"` and unprefixed crates omitting `links`. Bindings are checked in; `libclang` is not required. Rust FFI functions carry explicit `#[link_name = "pg_mdb_*"]` attributes. PlyByte also retains its runtime version guard verifying `(1, 0, 3)` before creating or opening a `.pbyte` database as defense-in-depth.

See `NATIVE-PROVENANCE.md` for upstream revisions and license notices (`Apache-2.0 AND OLDAP-2.8`).
