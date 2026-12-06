# Experimental staged index optimization

Baseline 967f667746e335a1f0795c40956bdfb95b5ac47c.
A cleared summary table is rebuilt in monotonically increasing big-endian
GameId order: use LMDB APPEND only there. Metadata and position keys retain
ordinary insertion. Position-only and summary-only rebuilds decode the complete
move tree but omit annotation text, which neither position projection nor
terminal classification consumes. Metadata indexing still decodes complete
records because duplicate fingerprints include annotations.

The independent branch adds a sparse-ID/annotated record regression and a
paired public-corpus CI workflow (25k and 100k rich). Both binaries use the
same benchmark source and identical compact seed. Individual metadata,
summary, exact-position and combined Reference transitions record wall time,
peak RSS, compacted physical bytes, record and query hashes. This is one
paired sample per tier/profile, not a tail-latency distribution or an
exclusive CPU profile. Adoption requires correctness and measured benefit.
No format or dependency changes. Do not merge before qualification.
