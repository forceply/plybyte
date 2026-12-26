# Convergence and release strategy

## Source authority

- Release engineering base: 21a840c3d13c1e15a3aa9c28f588515f3ff997a8 (correctness 49910554721, six-platform publication rehearsal 49910555400). This is not an approved published release.
- Profile research tip: 44e62637dd2156212ce0c6446308da7f139d5977 (56 commits diverged from base; experiments are evidence, not a merge authorization).
- Prior closure: bec7bf81238aff32149a3127271d57f60b663d94. Inspect unique fixes, not superseded branches wholesale.
- Main: 2ee31beceb9f58f10a2f070a88b40530a617fecb contains only presentation files and has 11 unique commits vs base. Merge main into the integration branch and resolve branding/evidence explicitly before publication. Preserve all genuine ancestry and repository ID.
- Do not touch existing research worktrees, including uncommitted changes. No restricted comparator source copied into the implementation.

## Profile choice: one logical database, distinct physical policies

Use a single authoritative LMDB environment and one canonical record/query contract. Retain three user-facing choices only if they remain genuinely distinct after final measurement:
1. Compact: minimal footprint, no mandatory positional acceleration; correctness never depends on an index.
2. Adaptive: intended default for interactive use, compact metadata and position acceleration selected conservatively, exact fallback for uncovered positions. Evaluate Adaptive+ density64/span16k first, compare density32 only if incremental coverage merits the additional storage. Prepared indexes and independent persistent coverage must not be conflated.
3. Full: opt-in reference workloads with deep, singleton and rare recurring evidence. Existing legacy Reference is the fallback full-occurrence implementation; packed Full-Recurring >=2 cannot replace it without preserving singleton behavior and documenting its latency. Avoid exposing both Personal and Reference as redundant new profiles; preserve or migrate old explicitly identified experimental layouts safely.

The measured 1M baseline compact file is 407.99 MB, legacy reference 4,900.82 MB (50050866012). In the isolated realistic 1M experiments (50135548541), Compact 407.19 MB, Adaptive V7 672.20 MB, Adaptive+64 807.21 MB, +32 859.59 MB; e4 occurrence 29.48 ms vs 3,266.43 ms prepared fallback, 27/72 depth probes covered with density64. These are isolated experimental tables, not final production profiles. In rich 100K (50135543007), Full legacy 1,102.92 MB, Adaptive 203.88 MB, Adaptive+64 213.06 MB and packed Full-Recurring 388.79 MB. Full-Recurring rare recurring batch 0.038 ms vs full legacy 0.033 ms and Adaptive+64 2.863 ms; deep singleton 1.842 ms vs full legacy 0.203 ms. Thus do not remove true Full blindly. Keep only verified profile benefits; report size, construction, update and query trade-offs, including uncommon workloads. No arbitrary index proliferation or new storage engine.

Production indexes require exact completeness metadata, collision verification, snapshot/generation consistency, atomic invalidation/rebuild and restart recovery. Queries must fail closed or use exact fallback, never silently approximate. Persist explicit profile/schema versions and test conversion/reopen/compaction. Preserve canonical JSONL backups.

## Dependency and interchange convergence

Single nominal ChessDB and Board96/moves2 identity. Published GigaChess =0.6.0, ChessDB and Exec =0.5.0, conformance =0.5.0, CBVault =0.8.0 (if 0.9.0 is published by freeze, assess it and requalify). Direct native CBH/2CBH import retains scope and loss receipts. Use PgnVault =0.2.0 independent core for reading, writing or both only when native logical facts, annotations, variations, output/error contracts and measured import/export benefit justify adoption. No proprietary binary decoding in PgnVault. Do not use a resident PGN driver where streaming suffices. If integration brings no material benefit or requires new shared primitive, document deferral and keep existing tested path. No duplicate production serializer as an unqualified experimental alternative.

## Acceptance and claims

Reuse previous evidence where exact runtime identity is verified, but final candidate must pass independently:
- 25K, 100K rich and 1M standard (plus rich scale and selected large corpus capacity when available); exact record, tree, full membership, occurrences and attachment-coordinate hashes; independent oracle, adversarial malformed inputs, cancellation and deterministic ordered pages.
- Durable insert/replace/delete, concurrent read snapshots, cross-process locks, crash/fault/cancel, reopen, compaction, profile changes and rebuild; 1M durability with exact restored canonical digest.
- Competitive same-runner workload matrix: native CBVault/ScidVault versions current at qualification; official SCID, best verified external engine paths, prepared separate from ordinary, equivalent workloads only. Measure storage, index construction, query p50/p95, CPU/RSS and mutation throughput; include dense and sparse/deep positions, metadata, material, annotations, variations, combined, opening aggregates/pages. Do not re-run every historical competitor unless relevant. Scope honest regressions; do not weaken safety or chase near-zero timings. Final paired baseline no >5% meaningful p95 or >10% RSS regression absent measured rationale and owner disposition.
- Public CI six OS/architecture, Rust 1.88, strict fmt/Clippy/doc/tests/OpenSpec, fuzz and provenance. Use exact source and registry-only locks. Nonpublishing six-crate archive rehearsal incl. external consumers and six native CLI builds, package identities, SBOM/license notices, hashes; no research packages or private artifacts. Keep publish guards closed until separate explicit approval.
- Clearly distinguish preview release from physical format freeze. Only publish qualified claims and add PlyByte to ForcePly after verified registry release.
