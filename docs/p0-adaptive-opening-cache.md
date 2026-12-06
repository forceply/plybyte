# Experimental incremental opening-cache selection

Baseline 967f667. The Rust API update_opening_cache_selection replaces the
desired set with at most 4096 positions. Retained exact aggregates are
reused only when the prior generation seal and complete cache digest
verify. Missing selections use full-game, all-variation replay; removing
selections does not scan games. A stale generation seal forces a full
rebuild, not reuse. The old configure API remains an explicit full rebuild.
The selection, values, generation and seal publish in one transaction.
The 200,000 build bucket bound includes retained aggregates; ID batches
are bounded to 256; annotation text is not materialized for replay.

The caller controls selection and eviction. This is a foundation for
application-driven adaptive caching, not automatic popularity selection,
an LRU implementation, a persistent byte budget, or an opening-depth
index. New positions still require a full corpus pass. No ordinary query
semantics or physical format changes. The candidate needs correctness
and real-corpus latency and storage measurements before adoption.


The combined candidate now exposes the lifecycle through the installed Python
and Node JSON transport. Durable receipt operations require the original
expected snapshot and a 16-element byte-array key; receipt lookup is
available on read-only handles and returns null if absent. Both use the
same Rust implementation, not separate language-side receipt stores.
The installed package probe tests cross-language retry, conflict, lookup,
and recovery after deletion. Cross-language source-version stability is
not guaranteed.

The paired lifecycle benchmark compares three repeats of retain, drop,
add and replace against explicit full reconstruction at 25k and 100k.
It checks all four scope/occurrence combinations for every selected key,
records cache/table bytes and verifies the final database. No automatic
selection or eviction is claimed.
