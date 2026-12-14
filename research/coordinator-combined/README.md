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

## Prepared explorer convergence

The V5-derived coordinator-only research lane streams generation-bound
exact hot mainline first rows directly into the existing
PreparedOpeningRowsBuilder. Unfiltered ordinary-game eligibility can use
the exact rows without header decoding; filtered requests reuse the
existing canonical metadata and record-kind evaluator. Unsupported or
cold targets retain the existing preparation path. No unchecked replay,
new persistent representation, or change to default production
preparation. Row decoding and directory admission are borrowed/streamed
rather than materializing a block of rows or a temporary key tree.
The existing shared builder enforces match/retained/working limits.

The separate coordinator-prepared suite exercises root, e4 and a real
cold middle-game target with both unfiltered and positive event
selection, normal vs experimental preparation, full continuation
statistics, ranked and resumed pages, retained bytes, zero-match-limit
rejection, same-snapshot control and paired A/A2/B/C/D/R/R2 timings.
Preparation latency is recorded separately from total prepare/count/
statistics/rows latency. Cold-target results intentionally expose the
unchanged fallback. These are new research changes requiring CI;
normal API remains unchanged. Neither GigaChess nor agent branches
are modified.

## Cold prepared explorer

The first prepared qualification (49329092091, e81bb8b) passed both
tiers and all 30 blocks. Rich 100K e4 preparation was 3.553 ms with
candidate executor/hybrid versus 7.044 ms Reference, but middle-game
preparation was 345.821 ms versus 0.109 ms. The latter still replayed
the whole corpus. This follow-up consumes conservative cold candidates
through the same header and exact checked mainline evaluator. Capacity
classes within a 512-ID group are merged into one 64-byte stack mask,
then emitted in ascending ID order, avoiding a candidate vector or
additional heap allocation against the prepared builder's budget.
Generation/shape admission, cancellation, duplicate candidate rejection
and exact final membership remain mandatory. Missing/stale coverage
falls back. The prepared test adds absent unfiltered/filtered positions
to positive hot/cold workloads. No claims of Reference parity until
the paired rerun passes. This is research-only.

## Shared native observer ablation

V5 rich 100K hybrid negative and OR were 601.354 and 536.300 ms
with candidate ChessDB; candidate Compact was 161.016 and 203.749 ms.
The hybrid-only entry passed use_summary=false into SharedWalk, selecting
observe rather than observe_native. The new opt-in experimental mode
uses the existing native observer and summary policy, with identical
checked replay, index, snapshot and query contracts. H/H2 are the old/new
executor binaries using this mode; B/D retain the previous hybrid mode
on the identical file in the same randomized block. The focused suite
covers negative, OR, middle, all branches, window, persistence, combined
and nested conjunction with replay-control and resumed-page parity.
Only successful paired measurements may establish recovery. No changes
to normal production entry points or to agents' worktrees.

## Mutable routed portfolio convergence

Agent candidate 57cf93dce3929c234892b6f67d4ee1dff5d6b212 passed
49345116509, including 25K and 100K projected queries and rich mutation
tests. It replaces Bloom with direct 22-bit candidate routing optionally
and introduces a new research seal format. This coordinator merge
reconciles the borrowed seal reader with the new format, streams routed
cold IDs directly into the existing prepared builder without a candidate
vector, and explicitly falls back for hot keys omitted from routing when
first-row coverage is absent. Exact mainline replay and metadata checks
remain authoritative. Two independently constructed hybrid files from
the same source contain Bloom or routed cold coverage, with identical
hot selection and packed metadata. H2/T compare the same candidate
executor and native observer on these files, and R/R2 remain full
Reference controls. No summary build in this experiment, to isolate the
position layout. All payload hashes, first/resumed pages, replay-control
and prepared resource-limit checks remain mandatory. The prototype is
not a release profile: in particular route build's current 25M-pair cap
and write amplification are outstanding scale constraints.

## Filtered prepared explorer metadata gate

The qualified V5 routed prepared run 49357240510 reduces rich cold middle
preparation to .121334 ms vs .098620 ms full Reference. Filtered root
and e4 still cost 88.816778 and 58.738842 ms, respectively; the selected
event has 27,142 root and 13,343 e4 matches. This experiment adds a
generation-checked exact short text gate using the existing canonical
packed metadata namespace. It borrows one current shard (sparse sorted
offsets or dense bitmap) and validates shape/cardinality/order once;
no candidate vector. The gate only excludes and leaves the existing
header evaluator, record eligibility, checked replay, builder limits
and cursor contract authoritative. Unsupported, uncertain, missing
or stale coverage falls back. T2 vs T isolates the gate with the same
routed physical file and same ChessDB candidate binary; full parity
and resource-limit checks remain. No production API or index format
change; eventual port must be reconciled with Agent 3's newer V7
namespace/overlay contract after that candidate qualifies.

## V7 convergence (diagnostic, not release promotion)

Integrated agent revision 35278e0396ff262ad04ee0b9385881cf4d3f8fd4,
which adds bounded partition construction, persisted bounded deltas and
coalesced durable batches. Its full mutation/scale acceptance remains
outstanding. Retain the agent's V7 storage implementation and namespace.
The coordinator's prepared reader must not treat the immutable base
alone as coverage. It now streams the sorted base range and the at-most
64 persisted edits, including delta-only rows, validating contradictory
deletes/adds and order; hot keys absent from cold coverage retain the
canonical fallback. The first-row visitor reads V7's count/max-ply
header, retaining streaming and final cardinality/max-ply validation.
No additional persistent format or new production opt-in. Added unit
tests for the merged reader, including overlay-only, invalid edits,
and callback error. The workflow runs research codec tests before
the paired prepared benchmark. Keep the previously qualified V5
evidence separate; V7 is a new candidate. T/T2 retain metadata-gate
ablation. ChessDB remains pinned to previously qualified a5bde9e for
this isolation; no speculative event or GigaChess dependency changes.

## V7 prepared consumer durable qualification

3233667 / run 49364281818 passed 30 paired blocks at both original
sizes. The routed rich 100K file is 203,878,400 B vs 147,542,016 B
Compact and 1,102,921,728 B Reference. T2 e4 preparation 4.145 ms vs
8.204 ms Reference; cold middle .08848 vs .12154 ms. The prior
qualification used unmodified snapshots. This follow-up adds an opt-in
prepared audit to the agent's existing durable harness, with targets
from the actual nonempty standard-start edited trees, hot/root/absent
targets and real event plus edited event predicates. Both prepared lanes
are checked against canonical replay control, including counts, full
continuations, ranked and resumed pages. Audit the original reader
after commit, new generation with old handle rejection, changed target
counts, inserted bulk batch, post-batch state, reopen/compact copy and
stale index fallback. Pins ChessDB 827672554c46df2da1b967b107f2c70c6e13e6f3
(platform qualification 49360173972), not an experimental GigaChess
dependency. A successful run would establish this consumer's mutation
contract, not publishable readiness or performance of the new executor.

## Final shared executor candidate matrix

Separate branch from the mutation audit, pin the same 827672554c
ChessDB candidate in the complete 30-block original 25K / rich 100K
coordinator query matrix, rather than the earlier a5bde9e. Published
ChessDB/GigaChess control, physical V7 routed and Bloom, old/full
Reference, native observer and same-binary controls remain. This
tests current combined behavior; compare earlier experiments
separately, not as a same-runner paired attribution between revisions.
GigaChess optimized replay is not invoked in this matrix; do not
claim three-library integration. Shared executor platform pass is
not sufficient to waive pending downstream material gates. No
publication or migration.

## Actual GigaChess prepared consumer (isolated research)

This branch adds a diagnostic record-local, 1/4-target exact mainline
consumer using native borrowed LMDB moves and the shared prepared row
builder. It compares checked traversal to checked certificate admission
plus reference or minimal role-plane replay in the same executable.
Both certificate arms include admission, not just warm replay. They
reuse only a live per-record certificate, never persist one or return
it outside the read transaction. Standard starts and <=256 plies are
admitted; other records retain checked traversal. Frozen admission lacks
a per-word poll, so cancellation is checked on either side of bounded
admission; this is not production cancellation acceptance. Refresh
caches before potentially cache-dependent en-passant equality. All
three arms preserve actual first occurrence, continuation, eligibility,
prepared counts, full statistics, page and resumed-page parity. The
full same-snapshot verification is separately measured and excluded
from each paired preparation time. The research feature requires the
explicit temporary GigaChess patch and replay-research feature; do not
merge it into default or all-feature production packaging. This does
not clear upstream strict primitive gates or ScidVault provenance.

## Fused multi-target consumer ablation

49378134182 passed both original tiers. Rich 100K: one target checked
532.403 ms vs role-plane certified 626.667 ms (1.1773 paired ratio);
four targets checked 1646.603 vs certified 1441.783 ms (.8763 paired
ratio), including admission. This does not compare against the better
one-pass alternative. Add mode 3 (checked fused) and mode 4 (certified
fused) to the same native consumer. A four-bit active mask ensures
one observation per visited endpoint and at most one hit per target.
Same immutable record, builder, admission cap and error handling;
no persisted proof or production API. Keep all prior arms and add
paired 3/0, 4/0, 4/3 and 4/2, compare endpoint counts and admission.
Full ordered membership and first-ply/continuation parity is audited
against normal prepared handles in legal 1000-row pages; replay
control first/resumed and all prior per-block checks retained.
Balanced order across 30 blocks. Not an index replacement; no
claim of speedup until measured.

## Fused checked reachability follow-up

49380378486 both tiers PASS, full ordered membership audit. Rich 100K
four-target separate checked 1711.066 ms, fused checked 632.293 ms
(paired ratio .36955), fused certified 725.640 ms (1.14782 versus
fused checked). Observed endpoints 23,389,121 -> 6,817,385.
Certification is not selected for this one-pass workload.
The new arm 5 uses the existing shared ExactPositionProbe per target,
one stack-bounded state array, removes proven-impossible targets as
well as matches, and supplies pre-move transition hints. Preverified
same-snapshot records only, no general suffix-validation waiver.
Pins exact 0c993c1b shared candidate; compares with modes 0/3/4
in the same binary. No performance claim until measured.
