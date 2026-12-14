# Central convergence — first paired combined screen

This is an engineering screen, not publication or an independent acceptance
verdict. The source branch is based on PlyByte V3
9f00c3449ed40ae1c79d7938557f8a7345075440, with the experimental packed metadata
portfolio included. The executor candidate is the independently screened
ChessDB consolidation a5bde9e41d421e2302649bc95043bb60bfd3a5a3.
GigaChess stays at registry 0.5.1 on every arm. Merely linking an uncalled
research replay kernel would not establish its contribution.

The original public native CBH smoke fixture (25K) is imported once without
lossy projection. Compact, learned-hot V3 + packed metadata and Reference
are derived from that same logical source, fully verified and compacted.
The setup/build times and physical bytes are separate from query timing.

| Arm | Shared executor | Physical profile / execution |
| --- | --- | --- |
| A / A2 | Published 0.4.0 | Compact normal (identical binary control) |
| B | Published 0.4.0 | V3 hybrid + packed metadata, experimental planner |
| C | a5bde9e | Compact normal |
| D | a5bde9e | V3 hybrid + packed metadata, experimental planner |
| R | Published 0.4.0 | Full Reference normal |
| R2 | a5bde9e | Full Reference normal |

Only the ChessDB and ChessDB Exec lock entries may change between builds.
The same physical files are reused across arms. Fresh read-only processes
are shuffled within each of 30 blocks. Timing covers the scoped native
query operation, not database open or output serialization. Open time is
recorded separately. Compare first and resumed pages, total counts and
complete opening statistics/returned rows. Snapshot identity is intentionally
excluded across separately constructed files; each cursor is exercised
within its originating snapshot. Preserve raw measurements, binary and
payload checksums. Mutable LMDB lock files are not immutable payloads.
The normal native execution of the published shared dependency is the
comparison reference, not a separately implemented chess oracle.

Candidate-vs-Compact speedup is not Reference parity. B/A combines a
physical-profile change and a planner change; D/B isolates the shared
dependency on the same hybrid file. D/R directly measures the desired
space/time compromise. R2/R checks shared dependency effects on the
incumbent full-index lane. No claim of full coverage or cold-cache timing.
No GigaChess production integration, migration or publication authorization.

## Correction after first completed screen

Run 49321704789 (ca41bddc8991b3b77a820fca39f361c89a53120f) completed
30 blocks. Compact 10,911,744 bytes, V3 + metadata 17,608,704 bytes,
Reference 111,607,808 bytes. All tested first/resumed pages, explorer
outputs and immutable payloads matched. However game 1 had no moves:
root, early, middle and terminal all had 25,000 matches, and Event07
had zero matches. Those cells must not be represented as evidence of
nontrivial positional or metadata-query leadership. Keep the original
result and do not retroactively change its labels.

The revised screen pins the V4 source 9c5739761a (native hot first-row
tier) and runs the original 25K and rich 100K corpora independently.
Choose a deterministic eligible standard-start game with at least 40
plies, actual nonempty event and valid rating, requiring distinct root,
first, middle and terminal semantic keys. Include e4 explicitly. Require
nonzero nonuniversal counts for representative queries, including
combined metadata + position, and no matches for the absent target.
Record the selected game, event, rating and exact FENs and require the
same selections across all processes. Add count-free pages and compare
each audited query and explorer to the same-snapshot replay control,
in addition to cross-arm parity. This is still not an exhaustive witness
or independent external chess oracle. GigaChess remains unchanged;
no stable API or production namespace change is promoted.
