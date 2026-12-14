# Compact native index and replay performance

## Why

The qualified native 0.3.0 candidate restores indexed-query leadership on
the measured published-driver and common PGN workloads, but pays substantial
storage and construction costs. Direct replay still lags SCID's specialized
native view. These are separate P0 engineering priorities, not grounds for
reopening the accepted storage engine or changing the logical contract.

## Scope

- GigaChess: minimal forward replay kernels over Board96/moves2, validated
  stream admission, transition facts, monotone reachability.
- ChessDB Exec: demand-specialized mainline execution, exact-position
  reachability, compiled predicate and candidate-plan improvements.
- PlyByte: native sequential reads, compact proof summaries, transactional
  compressed metadata and position indexes, hybrid hot/cold discovery.
- Cross-driver: optional native use of demonstrably reusable MIT primitives,
  separately qualified; no forced execution or storage unification.
- Use prior P3 evidence; do not repeat rejected storage-engine studies.
  Keep 0.3.0 qualification branch separate until an accepted change exists.

## Non-goals

No new storage engine, alternative board representation, legal-move ordinal
encoding, unverified production unchecked replay, approximate final results,
or copying SCID/Brett implementation code. No ScidVault clean-room changes
or transfer of restricted comparator implementation material. No publication
claim or format migration without evidence and owner decision.
