# Compact adaptive index investigation — first screen

Production control: bfd066974d6709604c125054a4e0f1bf3e6a5e86.
Specification and worktree parent: f8984398fc78f1a658f95dd29f99bf8b50130d6d.
Recovered raw baseline artifacts: public runs 49231506985 (production driver
comparison) and 49234644353 (realistic mainline replay and footprint).
The checksum manifest covers the downloaded raw artifacts, not original runner
files before upload. Existing P3 sealed v3/v4 packed singleton pages and
ordered hot streaming are prior art; this screen retains the mutable
Reference raw route values and measures packing only the singleton namespace.

B00: record page counts and payload bytes by table, raw key-tag and posting
row distributions, and repeated-key game cardinality. No per-tag physical
page attribution is claimed because tags share B-tree pages.
B01: 16- and 24-bit bucket prefixes, preserve all 48-bit route bytes and
opaque collision buckets exactly, cap groups at 256 rows/2048 bytes except
a single existing larger row; unchanged other position namespaces.
B06: group the existing exact metadata key prefixes, use delta-varint IDs.
Retain distinct legacy/folded keys and exact raw duplicate fingerprints.
No metadata semantic deduplication is claimed.
A05: paired raw header/moves point-get versus ordered cursor access;
verify alignment on this fixture, alternate order and retain 30 samples.
No assumption of general aligned record kinds in production.

The same pinned official LMDB wrapper is used in each arm. Separate
one-table copied control and candidate databases are compacted, reopened,
and compared byte-for-byte against the complete source cursor. A deterministic
sample of existing and perturbed keys is checked against the source and
timed with 30 samples. These are representation/physical-access screens:
no production integration, independent chess oracle, durable bounded
mutation, transaction-generation coupling, collision replay, rich branches,
cold cache, or full query acceptance. Do not project index-only bytes
directly into a shipping database size. The realistic mainline projection
is identical in derivation to the prior external native benchmark.

## First hosted audit finding and correction

Run 49242949038 at c842232: 25K codec unit test passed, but the full
physical screen failed on a nonempty secondary value. The folded count
namespaces 24–27 are not game-ID postings. They must remain raw, while
only namespaces 1–10 and 20–23 use the metadata posting codec. The
original failing job log is retained. The correction includes a raw
count regression case; no measurements from the failed process are
promoted.

## B04 cold-position screen

The new example builds three bit-sliced Bloom arms from checked replay
of every stored branch, using the 104-byte canonical ChessDB exact
position key. It deduplicates exact positions per record and groups
records by a 16-position rounded capacity with 64 sparse-ID lanes per
block. It tests 8/10/12 bits per capacity position, six/seven/eight
deterministic hash probes, compacted LMDB sidecar size, bit saturation,
candidate latency (30 samples), false positives and full exact
membership after replay verification. The independent full-corpus
membership collection uses the same canonical key and transition
primitive, not a separate engine; this is a screening oracle, not
independent acceptance. Sample targets include root, early/mid/late
positions and a kings-only probe (actual absence is determined by the
oracle, not assumed). No final result is derived from hash equality.
The first hosted scope is the realistic 25K-tier projected mainline
corpus; all-branch code remains to be qualified on rich fixtures.
The experimental sidecar is not transactionally admitted to production.
Length-class grouping is a measured storage hypothesis, not a final
mutable layout.
