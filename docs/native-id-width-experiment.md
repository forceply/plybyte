# Native ID width — independent attribution

Shared GameId and EntityId are u64, while native dictionary slots already use u32. Do not change the public contract or on-disk format based on this screen alone.

Compare 4-byte and 8-byte big-endian LMDB keys with the same 48-byte header values, identical logical IDs, 4 KiB native pages, durable writes, and 30 paired repetitions after warmup. Dense and sparse IDs near the 32-bit ceiling are covered. Measure full scans, random lookup, durable replacement, initial/final B-tree footprint and depth; A/A2 measures read-side noise. Write measurements are paired but have no A2 control. Build timings are descriptive, not a release gate.

Follow-up requirements: real PlyByte database header/summary/posting table workloads; 32-bit RoaringBitmap vs RoaringTreemap and ordered result vectors; high-water mark, deletion/reinsertion, cursor and snapshot semantics, cross-backend IDs beyond u32::MAX, migration/capability handling, p95 and peak RSS. Compare adaptive narrow physical encoding with unchanged wide logical API before considering narrowing public IDs. No truncation, wraparound, aliasing or unsupported silent conversion. Preserve existing production format and strict gates until explicitly accepted.
