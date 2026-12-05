# Temporary native preview dependency snapshot

Heed3 0.22.1, SHA-256 of registry archive:
62bd3538173398047e263a4cda42e3115aa5c905ac017e9ce72f0e62fd54ffa9.
lmdb-master3-sys 0.2.6 archive:
78b1f49b7494125af9b87ddb83cb4828d4ddbaf83c3ed132d5ebd0d43d02f525.
Official LMDB 1.0.3 revision d4dc8e21ddbcb0c3d6a53b3c19c87559fad2b402;
native files copied unchanged from benchmarks/lmdb-qualification/upstream/1.0.3.
The wrapper's runtime source is unchanged. Its manifest selects the local sys
crate. Sys build adds module.c and Linux libdl, generates signed error
constants from official headers into OUT_DIR, and refuses stale prebuilt
bindings. Requires a C compiler and libclang. No permanent upstream fork is
proposed. Replacement by maintained upstream official-source integration
remains desirable. External Cargo consumption is from a pinned Git revision
only until the dependency packaging/release strategy is explicitly approved.
MIT wrapper license, Apache-2.0 sys manifest license and OpenLDAP native
license/source notices retained. No publication authorization.
