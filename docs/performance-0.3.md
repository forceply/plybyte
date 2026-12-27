# PlyByte 0.3.0 — Qualification and Performance Evidence

## Final Release Candidate Summary (`7bc10c25fcc7e169fe0b5a938dcf3a6f3acbc8a2`)

All three public storage profiles (`Compact`, `Adaptive` default, and `ExtendedAdaptive` with `density32` / `span 16,384` / `max_selected 131,072`, plus optional `material_bounds`) share a single authoritative LMDB 1.0.3 `.pb` environment (`P0LAB09`, `format_revision = 9`) and identical canonical query, opening, and witness semantics.

- **Exact-revision 6-platform registry-only release rehearsal (`52043717919`, `4c017a0a`):** **PASSED (7/7)**. All six platforms (`linux-x64`, `linux-arm64`, `macos-x64`, `macos-arm64`, `windows-x64`, `windows-arm64`) packaged all six crates directly, passed unpacked external consumer tests (`abi`, `canonical`, `portfolio`, `research`) against Rust `1.88.0`, verified `plybyte-cli` across `compact`/`adaptive`/`extended`, verified link-conflict guards, and assembled `release-bundle` (`artifact 17949104755`, 18 files).
- **Exact-revision 6-platform correctness CI (`52043719260`, `4c017a0a`):** 12/13 jobs succeeded; `macos-15` was cancelled by workflow concurrency group before completing (superseded by final push `7bc10c25` run `52045420334`, plus `macos-arm64` passed `release-prepare.yml` in `52043717919`).
- **Final 0.3.0 candidate dispatches (`7bc10c25`):** `release-prepare.yml` (`52045419439`), `ci.yml` (`52045420334`), `external-native-bench.yml` `prod-durability-scale` (`52045421868`), `current-driver-bench.yml` (`52045424983`), and `external-native-bench.yml` `realistic-scid-retry` (`52045427570`).

## Decisive Same-Runner Profile Matrix (`52029302884`, `898f3e97`)

See [ADR-007](adr-007-final-native-profiles.md) for the full 25K, 100K rich, and 1M standard tables and policy rationale. Key standard 1M highlights (`artifact 17947083943`, `matrix.json` SHA-256 `b01f3cb7f124018e1b056ba9e0faf3284f9da2a0243fe1de07f1cfd2d8de79fc`):

| Profile | 1M Compacted Size | vs Compact | 72-Probe Coverage | Build / Ready | `witness_dense_e4_all` (`563,400` wits) | `witness_game_sweep_32` (`540,840` wits) |
|---|---:|---:|---:|---:|---:|---:|
| `Compact` | `407.19 MB` | `1.000×` | — | `12.95 s` | `9,338.84 ms` | `294,612.16 ms` |
| `Adaptive` *(default)* | `672.20 MB` | `1.651×` | — | `138.17 s` | `5,084.18 ms` | `5,124.60 ms` |
| `ExtendedAdaptive` (`density32`) | `859.59 MB` | `2.111×` | `30/72` (`12/12` @2 & @4) | `+37.58 s` | **`49.80 ms`** | **`54.27 ms`** |
| `Legacy Full` *(research control)* | `4,900.02 MB` | `12.034×` | `72/72` | `1,362.95 s` | `109.88 ms` | `110.64 ms` |

## Official SCID 25K Realistic Comparison (`52043726981`, `artifact 17949817550`)

Warm counted-page medians (ms, 100% oracle parity):

| Workload | `Adaptive` | `Compact` | `Extended` *(pre-fix)* | `Official SCID C++` | `ScidVault 0.3.0` |
|---|---:|---:|---:|---:|---:|
| `all` | `0.0013` | `0.0011` | `0.0017` | `0.00012` | `0.497` |
| `event` | **`0.0033`** | `4.890` | **`0.0032`** | `0.283` | `0.162` |
| `root` | **`0.0013`** | **`0.0010`** | **`0.0013`** | `0.0216` | `69.10` |
| `e4` | **`0.0157`** | `11.319` | `1.015` | `0.401` | `75.08` |

Prioritized `research_hybrid::exact_mainline_page` ahead of `occurrence_index::try_exact_page` in `7bc10c25` so `ExtendedAdaptive` retains `~0.015 ms` mainline pages while keeping `~49.8 ms` all-variation witness streaming at 1M.

## Historical Evidence & Explicit Scope Deferrals

Historical runs (`47317198597`, `49198254419`, `49198657190`, `49198257373`) remain preserved for context and are superseded by the 0.3.0 portfolio qualification above.

- **Shared `pgnvault-core = 0.2.0`:** Evaluated and deferred pending upstream `u16` NAG, null-move (`--`) read, and streaming move-indicator primitives; `plybyte-core::pgn` retains strict contract parity.
- **Python & npm bindings:** Deferred / excluded from 0.3.0 distribution.
- **Private BlindBase BBDB/BBRB & licensed ChessBase GUI comparisons:** Deferred (not part of public CI).
- **Physical `.pb` format freeze:** Deferred until 1.0; keep canonical JSONL backups.
