# Native LMDB 1.0.3 provenance

Heed3 0.22.1, SHA-256 of registry archive:
`62bd3538173398047e263a4cda42e3115aa5c905ac017e9ce72f0e62fd54ffa9`.
`lmdb-master3-sys` 0.2.6 archive:
`78b1f49b7494125af9b87ddb83cb4828d4ddbaf83c3ed132d5ebd0d43d02f525`.
Official LMDB 1.0.3 revision `d4dc8e21ddbcb0c3d6a53b3c19c87559fad2b402`;
native files under `lmdb/libraries/liblmdb/` copied byte-unchanged from
`benchmarks/lmdb-qualification/upstream/1.0.3`.

## Build-time symbol isolation (`pg_`)

`build.rs` keeps `lmdb/libraries/liblmdb/` untouched and generates namespaced
translation units in `OUT_DIR` using `pg_mdb_namespace.h` (mapping all 93
audited non-static LMDB functions and global symbols—public API, `midl`,
`module`, `MDB_DEBUG`, and Windows `mdb_tls_cbp`—to `pg_mdb_*`). The two MSVC
linker pragmas referencing `mdb_tls_cbp` / `_mdb_tls_cbp` are updated in the
generated `OUT_DIR/pg_mdb.c` copy (asserted to match exactly once each). The
static archive compiles as `pg_mdb` with Cargo `links = "pg_mdb"`. Checked-in
Rust bindings (`src/bindings.rs`, originally generated with `bindgen 0.71.1` /
`libclang 19`) expose `pg_mdb_*` with explicit `#[link_name = "pg_mdb_*"]`.
No default `libclang` dependency is required; only a C compiler is needed.

MIT wrapper license (`plybyte-heed3`), Apache-2.0 sys manifest license
(`LICENSE-APACHE`), and OpenLDAP Public License 2.8 (`LICENSE-LMDB`) retained.
No publication authorization is implied by this file.
