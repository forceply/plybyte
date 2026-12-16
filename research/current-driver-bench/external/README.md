# Current external chess database benchmark
Uses a generated public PGN with eight legal eight-ply lines, varying names and ratings,
and exact independently generated expected counts and first 25 fixture ordinals.
Each competitor imports identical PGN bytes. Timings are warm opened-handle query
latency (15 raw repetitions), import/index cost and physical footprint separately.
SCID uses SearchPos::setFilter and search_index from the pinned upstream C++ code.
ScidVault uses the same native SI5 family produced by SCID. Because ScidVault
0.2.0 pins ChessDB 0.4.0 and GigaChess 0.5.1, its comparator is built separately
from research/scidvault-legacy-bench rather than linked into pgn_compare.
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
