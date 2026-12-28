# PlyByte 0.3.0 — Historical Qualification and Performance Evidence

**Current release candidate:** see [final runtime qualification](qualification/030-final-runtime.md). The earlier profile experiments below are retained as historical evidence, not current release numbers.

All measurements below are tied to exact Git commits, workflow run IDs, and artifact SHA-256 digests. Indexed and warm query timings exclude initial import and profile construction and are not universal speed claims across every chess workload.

## Clean-Slate `.pbyte` Format and Profiles (`PBYTE030`)

PlyByte 0.3.0 exposes three public storage profiles over one authoritative `.pbyte` LMDB 1.0.3 environment (`FORMAT_REVISION = 1`, `INDEX_VERSION = 1`), with no backward compatibility to unpublished experimental `P0LAB05`–`P0LAB09` formats:
- **`Compact`**: minimal authoritative storage, exact native replay fallback.
- **`Balanced`** *(default)*: V7 routed cold-position fingerprints (conservative candidates verified by exact replay), learned exact hot rows, packed metadata indexes, prepared opening acceleration; optional `--material-bounds`.
- **`Extended`**: `Balanced` plus transactionally maintained compact-span complete-occurrence acceleration (`density32`, `span 16,384`, `max_selected 131,072`); exact fallback on every uncovered position.

Legacy `Full` / `Reference` is strictly a non-default `research` comparison control.

## Reconciled Pre-Rename Equivalent-Engine Baselines (`898f3e97`, `7bc10c25`, `36bd4641`)

### 1. Decisive Same-Runner Profile Matrix (`52029302884`, `898f3e97`)
- 25K realistic smoke: `artifact 17944335766` (`matrix.json` SHA-256 `6618e380a1b2c76aaa43a4b2b308799ff5b2dd7cdfb4d18d00dc78eede5e57e8`)
- 100K original rich: `artifact 17944183146` (`matrix.json` SHA-256 `9d4c5cff10ec2fde967c2dcedc8ab66aed5c27a9401bca5ac06e6b3bcebcd0a3`)
- 1M original public standard: `artifact 17947083943` (`matrix.json` SHA-256 `b01f3cb7f124018e1b056ba9e0faf3284f9da2a0243fe1de07f1cfd2d8de79fc`)

| Profile (1M Standard, `70,687,702` hits) | Compacted Size | vs Compact | 72-Probe Cov | Build / Ready | `witness_dense_e4_all` (`563,400` wits) | `witness_game_sweep_32` (`540,840` wits) |
|---|---:|---:|---:|---:|---:|---:|
| `Compact` | `407.19 MB` | `1.000×` | — | `12.95 s` | `9,338.84 ms` | `294,612.16 ms` |
| `Balanced` *(default)* | `672.20 MB` | `1.651×` | — | `138.17 s` | `5,084.18 ms` | `5,124.60 ms` |
| `Extended` (`density32`, `16k`) | `859.59 MB` | `2.111×` | `30/72` (`12/12` @2 & @4) | `+37.58 s` | **`49.80 ms`** | **`54.27 ms`** |
| `Legacy Full` *(research control)* | `4,900.02 MB` | `12.034×` | `72/72` | `1,362.95 s` | `109.88 ms` | `110.64 ms` |

### 2. Integrated 100K Rich & 1M Standard Transactional Durability (`52045421868`, `7bc10c25`)
All three profiles passed `prepare_profile_copy`, 30 rich single-record edits, 256-record idempotent batch insert + retry/conflict, pinned concurrent reader + stale prepared handle rejection, rollback/cancel, `verify()`, `compact_copy`, reopen, and identical pre/post-restored logical and witness SHA-256 hashes:
- **100K Rich (`artifact 17949494103`, `VmHWM = 1,605.3 MiB`, scratch `443.7 MB`):** logical SHA-256 `591c66b0f7e69bd13f08af96c8affcac447df657574c4a64cf0ff2ed816c9cae`, query/witness SHA-256 `c5f00563c25ce6e945caa11fcb38b0feda96bb394807f862a40c8949a8809cd3`.
  - `Compact`: `147.54 → 147.56 MB`, ready `3.53 s`, edit median/p95 `0.272 / 0.511 ms`, 256-ins `15.56 ms`, 255-del `6.53 ms`.
  - `Balanced`: `203.71 → 203.75 MB`, ready `24.82 s`, edit median/p95 `1.220 / 2.172 ms`, 256-ins `97.70 ms`, 255-del `72.26 ms`.
  - `Extended`: `216.31 → 216.41 MB` (`4,552` covered positions), ready `52.04 s`, edit median/p95 `1.593 / 3.080 ms`, 256-ins `171.26 ms`, 255-del `149.07 ms`.
- **1M Standard (`artifact 17950163868`, `VmHWM = 5,837.7 MiB`, scratch `1,777.3 MB`):** logical SHA-256 `f163a6dd2e315a0f29aebeca491256b3c364838c1e0a2b23dfa5efd4967539d5`, query/witness SHA-256 `f76c5f7b585c6e9e105f841b732acb9f211368ce66c7aacef0eb313ee76cd985`.
  - `Compact`: `407.19 → 407.21 MB`, ready `12.86 s`, edit median/p95 `0.527 / 1.194 ms`, 256-ins `6.30 ms`, 255-del `2.82 ms`.
  - `Balanced`: `664.60 → 664.69 MB`, ready `145.52 s`, edit median/p95 `1.534 / 2.037 ms`, 256-ins `87.46 ms`, 255-del `86.62 ms`.
  - `Extended`: `879.62 → 879.80 MB` (`30,750` covered positions), ready `304.11 s`, edit median/p95 `2.173 / 3.578 ms`, 256-ins `121.77 ms`, 255-del `213.47 ms`.

### 3. Unified Published Driver Comparison (`52045424983`, `7bc10c25` — 4/4 PASSED)
Identical canonical 100K synthetic games across `CBVault 0.9.1`, `ScidVault 0.3.0`, and `PlyByte 0.3.0` (30 rotated paired repetitions, exact count + first 25 IDs + continuation parity):

| 100K Classic Workload (median ms, `artifact 17950735819`) | `CBVault 0.9.1` | `ScidVault 0.3.0` | `PlyByte Compact` | `PlyByte Balanced` | `PlyByte Extended` |
|---|---:|---:|---:|---:|---:|
| `all` | `2.222` | `1.464` | **`0.004`** | **`0.004`** | **`0.005`** |
| `white_elo_2800` | `2.156` | `4.137` | `61.765` | `0.066` | **`0.054`** |
| `exact_root` | `16.212` | `30.422` | `0.012` | **`0.006`** | `0.007` |
| `exact_e4` | `39.083` | `36.990` | `155.937` | `0.077` | **`0.047`** |
| `root_ordinary` | `56.880` | `46.415` | `0.023` | **`0.014`** | `0.015` |
| `root_prepared_including_preparation` | `18.541` | `16.725` | `7.615` | **`7.590`** | `7.617` |

*(100K Native `artifact 17949504931` showed the same pattern: `white_elo_2800` `0.068 / 0.061 ms` vs `2.608 / 4.734 ms`; `exact_e4` `0.077 / 0.058 ms` vs `48.775 / 38.561 ms`; `root_ordinary` `0.017 / 0.017 ms` vs `64.218 / 50.631 ms`.)*

### 4. Official SCID Realistic Comparison (`52045427570`, `7bc10c25` — 2/2 PASSED)
Warm counted-page medians (ms, 100% oracle parity, `100K` realistic `artifact 17949878951`):

| Workload | `PlyByte Balanced` | `PlyByte Extended` | `PlyByte Compact` | `Official SCID C++` | `ScidVault 0.3.0` |
|---|---:|---:|---:|---:|---:|
| `all` | `0.0016` | `0.0012` | `0.0011` | **`0.00013`** | `1.938` |
| `event` | **`0.0035`** | `0.0040` | `17.936` | `1.089` | `0.657` |
| `root` | **`0.0013`** | `0.0015` | **`0.0009`** | `0.188` | `265.935` |
| `e4` | **`0.0163`** | `0.0186` | `43.607` | `1.866` | `288.753` |

## Explicit Scope Deferrals

- The earlier PgnVault 0.2.0 deferral is resolved by the published PgnVault 0.3.2 integration; see the final qualification above.
- **Python and npm bindings:** Deferred / excluded from 0.3.0 distribution.
- **Private BlindBase BBDB/BBRB & licensed ChessBase GUI comparisons:** Deferred (outside public CI).
- **Physical `.pbyte` format freeze:** Deferred until 1.0; keep canonical JSONL backups.
- **Dedicated `cargo-fuzz` targets:** Not present in workspace; deferred.
