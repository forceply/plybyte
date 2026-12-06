# Final official LMDB dependency decision

Retain official LMDB 1.0.3, Heed3 0.22.1 and 4096-byte native pages.
Owner accepted practical source a289b03439ba40f7846e9a75d4dae74e2f1e2f90
and integration df0364b7cc2d0a9c35d295d766fe41b6c98e07ee.
No storage-engine research, replacement driver, permanent native fork or
upstream patch is required.

Official 1.0.4 pristine source a2a8fb6c51ecbabae051ed2bf0c0230cc3bf9e5a
(tag object 78c43e3680c19fd2d3096ca4d8a79a9788b162e5) was hash-verified.
Run 47581863336 qualified six platforms and 144 sequential physical
consumptions (72 cross-version), including edits, verify, logical
export, queries and compact copies. This is not live process sharing.

Run 47588949683: Linux and macOS mixed-runtime producers passed; both
Windows producers failed. Dedicated 47590251345: all eight Windows
same/mixed-version arms failed. Underlying cause is not established.
The public practical API's Windows single-owner guard is containment,
not an LMDB fix. Keep all access through one owner, never mixed runtimes
against a live database. The raw research driver does not enforce this.
Sequential Windows interchange remains supported on tested revisions.

Final runtime-pair job 145914086959 in 47596336509 passed on Linux x86-64:
identical source/Heed lock except staged pristine LMDB version and
runtime guards, two reversed-order repeats, same 25k annotated corpus,
Reference preset, exact matching logical/query hashes and compacted
bytes. Median of the two build times 1.0.3 / 1.0.4: 21.9035 / 21.947 s.
Mean of the two per-run warm medians (ms), descriptive only:

| Operation | 1.0.3 | 1.0.4 |
|---|---:|---:|
| Counted exact first page | 0.103740 | 0.104814 |
| Opening aggregate | 0.007938 | 0.007997 |
| Counted metadata first page | 5.609778 | 5.658990 |
| Counted fragment first page | 28.154786 | 27.970504 |

Both arms compacted to 104407040 bytes. No compelling improvement.
The Linux 8 MiB isolated filesystem test under 1.0.4 returned
MDB_SHORT_WRITE (-30772), independently measured zero free bytes,
reopened the original committed prefix, verified both records and
absence of the failed receipt. Equivalent 1.0.3 fault recovery passed
47592843895. Earlier durable map-exhaustion, retained-reader and
post-commit process-death tests ran in isolated producer controls;
Windows 1.0.4 full combined suite did not finish because mixed sharing
failed first. No physical power-loss guarantee; no full six-platform
1.0.4 installed-language/package rehearsal; no broad performance
qualification beyond this paired 25k screen. Treat these as limitations
of the rejected upgrade, not reasons to expand research now. New
qualification would be required before any upgrade decision.

Evidence: benchmarks/lmdb-qualification/evidence/final-runtime-47596336509.
