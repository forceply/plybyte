# Local PgnVault 0.3.0 integration preflight (2026-12-28)

Not a registry or hosted release qualification. Baseline PlyByte `278bbed31a7fa250784e4c4d940f2bb2fee6e274`; candidate draft against unpacked PgnVault release archives for `a786749627c198a305ad579e314a74118ea02e58`, verified locally. Both binaries built with Rust 1.89.0 release mode and the identical qualification example. Scratch-only Cargo CLI overrides are not allowed in final release. Build environment Debian Linux x86-64. Five rotated measured rounds after excluded warmups.

| Corpus | Read median speedup | Write median speedup |
|---|---:|---:|
| 100,000 Lichess games | 3.70× | 2.81× |
| 25,000 rich annotated synthetic games | 1.87× | 1.76× |

Both corpora have identical complete logical game digests and exact per-record write/read round trips. Output bytes differ because PGN canonical formatting differs, not because annotations or variations were discarded. Write measurements sum serialization time to a byte-counting sink, not storage write or database index build. Local wait4 max RSS includes the fork-parent RSS floor and cannot establish a memory improvement; hosted isolated child measurements will follow. Raw reports include corpus and executable SHA-256, plies, timing rounds, emitted bytes and full semantic digests. The exact registry release must be verified before requalification; no speedup claim is final until then.

Full workspace all-feature tests and strict Clippy passed against these exact unpacked PgnVault archives. All three native profiles also completed a 100-game import, reopen, verify, PGN/JSONL export smoke with identical complete JSONL SHA-256.

Registry confirmation (2026-12-28): PgnVault 0.3.0 release and all package SHA-256s verified. PlyByte production locks now reference registry-only crates with exact hashes; preflight archive overrides removed. Hosted qualification remains pending. Historical excluded sealed-research experiments are not part of the published workspace.
