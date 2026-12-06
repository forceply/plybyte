# P7 — owner-accepted practical native candidate

Exact candidate dependency:
```toml
plybyte = { git = "https://github.com/itshak/plybyte.git", rev = "a289b03439ba40f7846e9a75d4dae74e2f1e2f90" }
```
Use existing feature settings, including cbvault if required; no change
to BlindBase's current pin by P0. Original accepted preview:
f3b60721e205c79c06a03563a09ba67d297d1cfd. Integration checkpoint
df0364b is accepted but is not the exact artifact source. Candidate
manifest docs/practical-native-02-candidate.json; 8/8 correctness,
6/6 external native consumers, 14/14 package rehearsal, 19/19
installed-language qualification at the previous native-equivalent
revision. All 21 distribution files hash-verified and retained.

## Adopt through a separate experimental P7 pin

- NativeDatabase::read scopes a ReadSnapshot. mainline(id) returns
  borrowed moves2 via MainlineView; visit_variations(id, visitor)
  traverses depth-first with borrowed VariationView and transient path.
  Never retain mapped data beyond the snapshot; annotations still owned.
- ReadSnapshot::headers / visit_headers preserve caller order and
  duplicates (10,000 ID cap; 1,024-header working windows).
- import_batches_with_progress / import_pgn_with_progress /
  import_records_with_progress publish ImportReport only after durable
  batch commit. ImportFailure.progress identifies committed prefix;
  callback errors do not undo earlier commits. Batch size 1..2048.
- NativeDatabase::commit_idempotent(expected, MutationKey([u8;16]),
  mutations, cancel) returns CommitReceipt with original snapshot and
  allocated IDs; ReadSnapshot::mutation_receipt reads it even read-only.
  Persist the original request, expected snapshot and stable key in
  application intent before sending; on restart query receipt then retry
  the identical request. New payload or expected snapshot under same key
  conflicts. Receipt retention is indefinite; no arbitrary future-version
  fingerprint guarantee. Do not retry against a separately writable fork.
- fragment_page supports exact_total=false for bounded first/next page
  without a count; count explicitly when required. FRAGPAGE2 invalidates
  old fragment cursors. On StaleCursor discard cursor and refresh from
  a fresh snapshot; never reinterpret old cursor bytes. Do not silently
  substitute count-free results for an exact count.
- capabilities(cancel) reports snapshot, index coverage, resource
  settings and borrowed-view support. independent_process_sharing=false
  on Windows; share one owning handle in tandem GUI/MCP, including
  read-only access. Separate opens return Busy. Keep database directory
  writable for .plybyte-owner sidecar; avoid hardlink aliases and older/raw
  native processes. Never delete a live sidecar.
- configure_opening_cache and update_opening_cache_selection allow explicit
  exact unfiltered cache selection and fast retain/evict. Other queries
  fall back. Frequency-selected policy remains separate; do not enable it.
  Preserve automatic planner, compact/reference presets, cancellation
  and existing BBDB/BBRB/CBVault database support.

## Migration and acceptance

No production data migration. For an experimental compatible upgrade,
close all handles, create and verify a native compacted copy and canonical
JSONL backup, preserve original unchanged, open copy with exact new
pin, verify records/counts/source/generation/search/opening, exercise
durable mutation/receipt recovery/cancellation and reverify. Native copy
preserves IDs and receipts; logical export is not a promise to preserve
IDs, cursors, receipt metadata or source identity. Do not reimport solely
to add optional indexes; use explicit maintenance. Sequential old-writer
receipt preservation passed all six platforms (47592843895).
Keep runtime 1.0.3, same process ownership, no live mixed binaries.
If any issue arises, close the new candidate and restore the unchanged
original, not an unverified reverse migration.

P7 owns application acceptance and must explicitly report the candidate
revision, GUI/MCP tandem tests, snapshot/receipt behavior, actual
application timings, and remaining concrete API needs before moving
the accepted pin. No private code/data in public CI. P0 will not edit
P7's worktree or change the production backend selection.

Final source-revision controls 47596336509 passed all seven jobs.
Independently built 967f667 and accepted-source-equivalent 32d0f49
recovered identical mutation requests (all five mutation variants),
original allocated IDs, generation and compaction in both directions
on six platforms. This is a tested pair, not a future format/fingerprint
contract. Practical native milestone accepted by owner; P7's actual
experimental application adoption remains independent.
