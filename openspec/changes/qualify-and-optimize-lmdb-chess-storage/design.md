# Design

One authoritative native environment; named logical collections. Compare
monolithic PBX2 to separable header/start+contiguous moves2/sparse annotation
tree, all with stable game IDs and explicit binary byte order. Shared game
codec verified by reconstructing original bytes and decoding to original Game.
Use reversible 40-byte position keys, 16-byte ordered occurrence tuples
(big-endian game u64, ply u32, next word+1 u32; zero means no next move),
and explicit variation paths. Evaluate flat keys, DUPSORT|DUPFIXED,
delta-varint lists, and later adaptive segmented blocks and transactional
generation updates. The delta-list control is not a mutable final index.
Do not introduce native-endian MDB_INTEGERKEY into the portable schema.

Official release source hashes are pinned in upstream.json; compile each
generation in a separate executable. Do not mix native symbols within one
process. All access is durable by default (no NOSYNC/NOMETASYNC/WRITEMAP).
Use NOSUBDIR to compare one data file plus ephemeral lock; copy only data
after close or native compact-copy. Cross-platform consumers copy into
private disposable scratch and create their own locks. Never overwrite a
mapped file. Sealed distribution uses immutable generation files plus a
manifest, with safe retirement after last reader (still to qualify).

Initial screen: 25k canonical mainlines, all 14 layout/page/load combinations,
3 runs, all byte equality after read/write/compaction, raw native stat and
latency. Later 100k/1M/scale, full annotation trees and difficult metadata/
position query workloads, independently checked. The small portability
fixture is all 11 shared semantic games including Chess960 and variations.
Capture platform architecture, runtime native version and page size.
Pinned read transactions never escape a native operation; production reader
lifetimes/cancellation and max readers must be bounded before publication.
