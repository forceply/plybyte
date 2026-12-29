# Standalone typed native import comparison — GO for architecture separation

Exact proof 2dd970113ec674366c193adcd733e6902ad9f03c, [run52569168646](https://github.com/forceply/plybyte/actions/runs/52569168646) passed. Artifact18165186916 independently downloaded SHA256 2975d76f18f72de360447215887855efebb8aeb55ec56ea3eee908a4bb4d8269 and every internal raw file checksum verified. Actual published PlyByte0.3.0 and CBVault0.9.1, both arms same binary, source and destination API, same profile Balanced and 256-record commit batches, no PGN or intermediate text. The candidate is simply the same orchestration outside the PlyByte facade using authoritative CBVault typed records and PlyByte native batch API. Full CLI converter prototype independently compiles with this exact extraction prefix (source SHA256 93ce3e58d56e36f8d088753bdc23b2d1ba3a3d254cdf9f1fb9079c2b9d66a39a).

Public corpus native-manifest smoke (25,000 distinct playable games) exact validated member checksums, both classic CBH and 2CBH. Four interleaved timing pairs per format; separate allocation tracking pair per format, timed without allocator counters active. All 20 independently imported/reopened databases exact ordered full canonical record SHA, committed record count, snapshot generation, coverage, catalogue and allocated storage bytes; both fixture suites, 5/5 independent test functions, including nested variations and annotations across two source formats/read modes, Board96 and null moves, cancellation committed prefix and cross-backend typed identity. These tests concern all represented facts, not a promise to preserve every native ChessBase vendor annotation.

## Results

| Format | Former facade import median s | External import median s | Geometric paired old/new [95% CI] | Former/external whole process RSS median KiB |
|---|---:|---:|---:|---:|
| CBH | 4.309970 | 4.318494 | .99769 [.98480,1.01075] | 66,774 / 66,798 |
| 2CBH | 4.348375 | 4.389207 | .99510 [.97820,1.01229] | 88,876 / 88,702 |

Import timer excludes database creation, readback verification/export/reopen, and process startup. RSS includes the whole process and associated mmap. Four paired blocks, t(3) log-ratio interval. Small timing differences are not a material slowdown on this measured host/corpus; no universal performance claim.

| Format | Allocations (both arms) | Reallocation calls (both arms) | Cumulative requested allocation/reallocation bytes (both arms) |
|---|---:|---:|---:|
| CBH | 4,801,433 | 4,235,625 | 3,806,347,585 |
| 2CBH | 4,839,897 | 4,286,775 | 3,878,713,500 |

Identical allocation requests indicate the extraction adds no additional allocation/copy overhead. Cumulative requested bytes are not simultaneous live memory. Existing owned typed Record moves into the native mutation sink; no extra owned tree or serialization. Native format decoder continues to be authoritative upstream.

| Format | Ordered complete logical record SHA256 (all arms) | Allocated storage bytes |
|---|---|---:|
| CBH | ff0f7b4e302da1e62aaec202de82dfb705f4c3bae61020609e67f94048cbe2ba | 34,443,264 |
| 2CBH | 6b5b6aad2ab7db9837f44411879981d5c472f2890a36aace04caeeae7e1130e9 | 34,476,032 |

Both include exactly 25,000 selected games, no removed/duplicate IDs, identical order and provenance. Native coverage explicitly records unsupported source facts: CBH 41,839 source annotation items with 25,088 unrepresented, 2CBH 50,732 with 33,981 unrepresented; both 9,779 symbols and 6,972 text items, metadata coverage incomplete. Source-specific proprietary unsupported types are not lost because of the extraction; exact same exposure and omissions in either arm, no claim of lossless preservation beyond existing typed projection.

## Disposition

Recommend removing the direct optional CBVault dependency and feature from the public storage facade, a breaking pre-1.0 minor release (0.4.0). No new public bridge package necessary for the currently observed direct consumer/CLI needs. Keep the standalone converter/CLI with direct CBVault typed stream and native PlyByte sink, independent Cargo workspace/lock; application and library consumers already having both drivers can do the same. Independent registry-only GigaChess0.6.1/PgnVault0.4.1 core proof exists in d30c93f8d7735365d69c99cd3ba32fb6546dcbc0, no CBVault packages in its root lock, all-target checks and core11/11; CLI proof uses actual compatible older published graph until CBVault0.10 verified. No main merge, package release, or premature pin. Final release scripts, CI/workflow, standalone CLI compatibility, public migration docs and full core qualification still need deliberate migration/authorization.
