# Secondary metadata coverage experiment

Baseline: a289b03. Compare Compact (no secondary table), full metadata
coverage and a narrow player-name/prefix plus duplicate-digest index.
The narrow experimental binary uses incompatible P0SEL schema markers
so qualified binaries reject its files. The source substitution happens
only on isolated CI runners; no production format or flags change.
Unsupported predicates conservatively return no narrowing. AND can still
use a supported child; OR with an unsupported child must fall back.
The exact semantic filter remains authoritative. Same verified 25k and
100k corpora; three warm first-page samples, exact total, complete ordered
membership digest, page digest, full logical export hash, native physical
table and compact-copy bytes, staged build time and peak memory. Retain
all results and do not adopt without measured practical value.
