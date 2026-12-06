# plybyte-lmdb-sys

Internal bindings for the pinned official LMDB 1.0.3 source, derived from lmdb-master3-sys.

## PlyByte distribution

This internal crate compiles pinned official LMDB 1.0.3 C sources. Cargo links identity is lmdb; do not combine unprefixed LMDB implementations. Bindings are checked in; libclang is not required. See NATIVE-PROVENANCE.md for upstream revisions and license details.

Do not combine with packages that omit or misdeclare Cargo links. On Linux x64, an actual consumer of lmdb-master-sys 0.2.6 resolved both version functions to LMDB 0.9.70. Cargo links cannot guarantee native symbol isolation in this case. PlyByte checks the runtime version when creating or opening its database, but this check is not a general symbol-isolation guarantee.
