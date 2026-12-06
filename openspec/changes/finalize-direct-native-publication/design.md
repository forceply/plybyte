# Design

The ordinary workspace defines the seven registry package identities. Cargo normalizes path dependencies with explicit registry versions; packaging scripts never edit source or manifests. Coordinated rehearsal uses a local registry with checksum-verified pinned archives, including the exact unpublished CBVault source revision. Final registry preparation requires published upstream dependencies and no source patch or Git runtime dependency.

Official LMDB 1.0.3 source bytes remain unchanged. Bindings are checked in, with target-specific native types and constants. Regeneration is an isolated maintainer tool. Cargo links=lmdb reflects the unprefixed native symbols, not a claim of coexistence with packages that omit links. The support crates are implementation details, not independent stable API commitments.

Historical redb and alternate storage experiments are reproducible from their original commits; current production indexing has no redb feature. Index remains separate from native. Rust/CLI qualification is independent from language-lab research.

P0 retains ownership of the ChessDB 0.2 and facade migration. The current coordinated rehearsal still uses the starting checkpoint's ChessDB 0.1 contract, not the final publication dependency graph.

Actual Linux x64 collision: lmdb-master-sys 0.2.6 has no Cargo links identity. Both version calls returned 0.9.70 instead of PlyByte returning 1.0.3. Runtime version checks cover create/open, but cannot guarantee isolation of arbitrary symbols. Mixing independent unprefixed implementations is unsupported.
