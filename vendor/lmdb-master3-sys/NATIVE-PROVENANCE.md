# Temporary native preview dependency snapshot

Heed3 0.22.1, SHA-256 of registry archive:
62bd3538173398047e263a4cda42e3115aa5c905ac017e9ce72f0e62fd54ffa9.
lmdb-master3-sys 0.2.6 archive:
78b1f49b7494125af9b87ddb83cb4828d4ddbaf83c3ed132d5ebd0d43d02f525.
Official LMDB 1.0.3 revision d4dc8e21ddbcb0c3d6a53b3c19c87559fad2b402;
native files copied unchanged from benchmarks/lmdb-qualification/upstream/1.0.3.
The wrapper selects the local sys crate, retains upstream notices, and updates crate paths and Windows lint-only expressions. Sys build adds module.c and Linux libdl, uses checked-in declarations generated from the official header with bindgen 0.71.1 / libclang 19. Platform-specific constants and enum representation are expressed in portable Rust. Requires a C compiler, not libclang. No permanent upstream fork is
proposed. Replacement by maintained upstream official-source integration
remains desirable. The ordinary workspace uses the planned registry package identities. No native source changes or symbol prefixing.
MIT wrapper license, Apache-2.0 sys manifest license and OpenLDAP native
license/source notices retained. No publication authorization.
