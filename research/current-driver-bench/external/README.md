# Current external chess database benchmark
Synthetic mode uses a generated public PGN with eight legal eight-ply lines, varying names and ratings. Realistic modes use independently verified public ChessBase corpus mainlines, with explicit derivation counts and exclusions; the projected PGN normalizes event/round, omits annotations and restricts early position membership to equivalent inputs. Both have independently generated expected counts and first 25 ordered fixture ordinals.
Each competitor imports identical PGN bytes. Timings are warm opened-handle query
latency (15 raw repetitions), import/index cost and physical footprint separately.
SCID uses SearchPos::setFilter and search_index from the pinned upstream C++ code.
ScidVault 0.3.0 queries the same native SI5 (SI4 for Brett) family produced by SCID,
with the same typed query adapter as all PlyByte profiles in pgn_compare.
Brett uses SI4 and its actual event postings accelerator. RuruChess uses its native importer, GameDatabase
and PositionIndex. En Croissant uses the actual pinned Aix extension and upstream
PGN-to-Aix Low encoder, SQL predicates from the application backend; not full GUI
latency. Its query counts and first IDs are computed in one materialized relation.
No GPL implementation is copied into shipping PlyByte packages. External adapters
are compiled/executed only in disposable upstream checkouts. Do not generalize
these synthetic early-opening results to real-world complex searches or claim
full record parity. Exact output checks are mandatory before admitting timings.
Official SCID: 4a0d935680980ef135db089d7292bac18f76b1ca.
En Croissant v0.16.2: 5c5a83a2f419d028e4af355ed882f80852dd7972.
Aix dev-13ea5fd: 13ea5fd6530028edbde6ad5de929ea8de1531737.
Brett: 61cf21fa7f9a05f7031df5287e20b04741d9a7be.
RuruChess: 94adcdf7292df1fff3e6f6c4d25bc206bc44d229.


The official SCID pin is the default-branch 2026-11-25 snapshot (seven commits beyond v5.2.202603); it is not described as the exact release tag. En Croissant 0.16.2's release job downloaded the exact pinned Linux x86-64 Aix dev-13ea5fd extension (see https://github.com/franciscoBSalgueiro/en-croissant/actions/runs/49008093300/job/150740369229). This measures the real backend, not the whole GUI, and uses four DuckDB threads. Brett pin is v0.3.3, not the newer v0.3.5; RuruChess pin is the December 11 commit, two commits before v4.2.0. All qualification receipts must include the explicit comparator file and all measured workloads; three PlyByte results alone cannot pass external qualification.
