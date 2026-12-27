# ADR-007: Final Native Storage Profiles for PlyByte 0.3.0

Date: 2026-12-27
Status: Accepted for PlyByte 0.3.0 native release qualification (physical format NOT frozen before 1.0)
Authoritative OpenSpec: `openspec/changes/qualify-plybyte-030-portfolio-release` (decision revision `15a3d82`)

## Context

PlyByte requires a coherent, honest storage profile portfolio over a single authoritative `.pb` LMDB 1.0.3 database environment and a single logical record/query contract (`ChessDB 0.5.0`, `GigaChess 0.6.0`, `Board96`, `moves2`). Earlier development prototypes exposed `Compact`, `Personal`, and `Reference` (`Legacy Full`), where `Reference` consumed **4.90 GB** and took **22.7 minutes** to build at 1,000,000 games due to indexing ~54.3 million singleton positions.

Subsequent compact/adaptive research (`44e6263`, `5598d95`, `10a045f`, `6e4d3fb`) demonstrated that V7 routed cold-position fingerprints, learned exact hot rows, and packed metadata shards achieve sub-millisecond exact and metadata search at a fraction of `Legacy Full`'s footprint, while a compact-span complete-occurrence layer eliminates the dense witness-streaming gap.

## Decision

PlyByte 0.3.0 exposes **three** public storage profiles via `StorageProfile` / `ProfileOptions`, all sharing one authoritative `.pb` LMDB 1.0.3 environment, one logical record schema, and identical query/witness semantics:

1. **`StorageProfile::Compact`** — Minimal authoritative storage (`headers`, `moves`, `annotations`, `variation-moves`, `entity-names`, `record-facts`). No mandatory acceleration tables; exact native replay fallback on every query. Intended for file transfer, copying, archives, conversion, and bulk import/staging.
2. **`StorageProfile::Adaptive` (default)** — Production promotion of V7 (`pb-adaptive-v1-*`, `pb-meta-v1-*`):
   - Routed 22-bit cold-position fingerprints (`pb-adaptive-v1/f/` base buckets + bounded 64-edit transactional overlays `pb-adaptive-v1/d/`). Fingerprints are conservative candidates only and **never** prove membership; every candidate is verified by exact replay.
   - Selected exact hot-position bitmaps (`pb-adaptive-v1/h/`, up to 512 learned recurring positions) and exact first-mainline continuation rows (`pb-adaptive-v1/r/`, up to 16 hot positions) accelerating both ordinary and prepared opening exploration.
   - Packed sharded canonical metadata postings (`pb-meta-v1/`) and borrowed exact-text shard gating (`ExactTextGate`).
   - Optional `ProfileOptions::with_material_bounds(true)` (`pb-matbounds-v1/`, 32 B/record) for selective material-predicate pruning (off by default because opposite-bishop queries can be neutral/adverse).
3. **`StorageProfile::ExtendedAdaptive`** — Everything in `Adaptive` plus a transactionally maintained compact-span complete-occurrence accelerator (`pb-occ-v1-state`, `pb-occ-v1/k/`, `pb-occ-v1/o/`) using policy **`threshold = 32`, `span = 16,384`, `max_selected = 131,072`**.
   - Every key present in `pb-occ-v1/k/` stores complete, sorted, verified `Hit` rows across all games and all variations, maintained atomically in the same LMDB write transaction as logical records.
   - Every uncovered position (and any stale generation) automatically falls back to Adaptive routed candidates and exact canonical replay.

**Legacy `Full` / `Reference` is NOT a public 0.3.0 profile.** It is retained strictly as an internal benchmark/compatibility control under the non-default `research` feature. Legacy `Personal` and `Reference` presets are not resurrected in the public CLI or `StorageProfile` API.

## Decisive Same-Runner Evidence (`CI 52029302884`, commit `898f3e97`)

All arms ran on the same `ubuntu-24.04` runner over the verified public CC0/maintainer-annotated corpora with 100% canonical SHA-256 identity parity on every query page, opening aggregate, and witness stream:
- 25K realistic smoke (`artifact 17944335766`, `matrix.json` SHA-256 `6618e380a1b2c76aaa43a4b2b308799ff5b2dd7cdfb4d18d00dc78eede5e57e8`)
- 100K original rich (`artifact 17944183146`, `matrix.json` SHA-256 `9d4c5cff10ec2fde967c2dcedc8ab66aed5c27a9401bca5ac06e6b3bcebcd0a3`)
- 1M original public standard (`artifact 17947083943`, `matrix.json` SHA-256 `b01f3cb7f124018e1b056ba9e0faf3284f9da2a0243fe1de07f1cfd2d8de79fc`)

### Footprint, Coverage, and Build Cost (Decimal MB)

| Profile | Rich 100K Size (MB) | Rich 100K Cov/72 | Rich 100K Build | Standard 1M Size (MB) | Std 1M vs Compact | Std 1M Cov/72 | Standard 1M Build |
|---|---:|---:|---:|---:|---:|---:|---:|
| `Compact` | `147.54` | — | `4.24 s` | `407.19` | `1.000×` | — | `12.95 s` |
| `Adaptive` (V7 default) | `203.88` | — | `25.39 s` | `672.20` | `1.651×` | — | `138.17 s` |
| `Adaptive + Material Bounds` | `207.35` | — | `+17.21 s` | `706.88` | `1.736×` | — | `+78.84 s` |
| `Extended density64 (16k)` | `213.06` | `23/72` | `+6.18 s` | `807.21` | `1.982×` | `27/72` | `+35.10 s` |
| **`Extended density32 (16k)` (selected)** | **`215.46`** | **`27/72`** | **`+6.68 s`** | **`859.59`** | **`2.111×`** | **`30/72`** | **`+37.58 s`** |
| `Extended recurring >=2 (4k)` | `388.79` | `38/72` | `+15.76 s` | `1,441.99` | `3.541×` | `37/72` | `+63.95 s` |
| `Legacy Full` (control only) | `1,102.92` | `72/72` | `147.45 s` | `4,900.02` | `12.034×` | `72/72` | `1,362.95 s` |

### Selected Read & Witness Medians at Standard 1M (ms)

| Workload (1M Standard) | `Compact` | `Adaptive` | `Extended (density32)` | `Extended (rec >=2)` | `Legacy Full` |
|---|---:|---:|---:|---:|---:|
| `exact_dense_e4` page (`559,527` hits) | `999.75` | `0.07–0.16` | `0.07–0.16` | `0.07–0.16` | `0.034` |
| `exact_sparse_recurring` page (`2` hits) | `8,632.60` | `0.28–0.38` | `0.28–0.38` | `0.28–0.38` | `8,637.41` |
| `exact_deep_singleton` page (`1` hit) | `8,664.73` | `0.17–0.26` | `0.17–0.26` | `0.17–0.26` | `8,635.31` |
| `material_three_queens` (`389` hits) | `10,185.87` | `10,184.30` (`435.01` w/ bounds) | `10,184.30` (`435.01` w/ bounds) | — | `1,249.52` |
| `opening_e4_ordinary_combined` | `3,078.18` | `531.55` | `531.55` | `531.55` | `577.81` |
| `opening_e4_filtered_event_prepared` | `2,411.94` | `764.70–767.13` | `764.70–767.13` | `764.70–767.13` | `1,247.06` |
| `witness_dense_e4_all` (`563,400` wits) | `9,338.84` | `5,084.18` | **`49.80`** | `52.73` | `109.88` |
| `witness_game_sweep_32` (`540,840` wits) | `294,612.16` | `5,124.60` | **`54.27`** | `54.55` | `110.64` |
| `witness_midfreq_4_31_batch16` (16 q) | `146,866.23` | `6.14–6.59` | **`5.48`** | `0.15` | `0.15` |
| `witness_rare_recurring_2_3_batch16` (16 q) | `148,727.11` | `5.24–5.84` | **`4.21`** | `0.15` | `0.08` |
| `witness_deep_singleton_batch16` (16 q) | `148,714.67` | `7.31–7.92` | **`6.82`** | `6.76` | `0.28` |

### Why `density32 (span 16,384)` Wins for `ExtendedAdaptive`

1. **Decisive win over `Adaptive` on dense occurrence evidence:** At 1M standard, `ExtendedAdaptive` cuts `witness_dense_e4_all` (`563,400` witnesses) from `5,084 ms` to **`49.80 ms`** (**102× speedup**, and **2.2× faster than Legacy Full's `109.88 ms`**) and cuts `witness_game_sweep_32` from `5,124 ms` to **`54.27 ms`** (**94× speedup**, **2.0× faster than Legacy Full**), at `+187.39 MB` (`+27.9%` over Adaptive, `2.11×` Compact) and `+37.58 s` incremental build.
2. **Why `density32` beats `density64`:** For only `+52.38 MB` (+6.5%) at 1M and `+2.40 MB` (+1.1%) at rich 100K — and nearly identical build time (`37.58 s` vs `35.10 s` at 1M) — `density32` reaches **100% (12/12)** held-out coverage at both ply 2 and ply 4 (`30/72` total at 1M vs `27/72`, and `27/72` at rich 100K vs `23/72`), cutting `witness_game_sweep_32` at 100K from `5.95 ms` to `5.12 ms`.
3. **Why `recurring >=2` was rejected as default Extended policy:** At 1M standard, `recurring >=2` adds **`+769.79 MB`** over Adaptive (`1.44 GB`, `3.54×` Compact) and tracks `1,499,776` positions (49× more tracked keys than `density32`'s `30,750`), increasing build time and per-mutation write fanout while providing **zero speedup** on `witness_dense_e4_all` (`52.73` vs `49.80 ms`) or `witness_game_sweep_32` (`54.55` vs `54.27 ms`). On uncovered mid-frequency and rare-recurring 16-query batches, `density32`'s exact Adaptive V7 routed fallback already completes in `4.2–5.5 ms` (`~0.26–0.34 ms/query`).
4. **Honest trade-off vs omitted `Legacy Full`:** On uncovered deep singletons (`witness_deep_singleton_batch16`), `ExtendedAdaptive` falls back to routed candidates + exact replay (`6.82 ms` for 16 queries = `0.43 ms/query` at 1M) vs `Legacy Full`'s `0.28 ms`. Avoiding `Legacy Full`'s `4.90 GB` storage and `22.7 min` build cost is a deliberate, documented trade-off; exact fallback guarantees identical results on every position.

## Versioning, Compatibility, and Safety Boundaries

- **Single authoritative LMDB environment:** All profiles store logical records in the same tables (`headers`, `moves`, `annotations`, `variation-moves`, `entity-names`, `record-facts`) and production accelerators in dedicated `pb-*` keys inside `meta` (`pb-profile-v1`, `pb-adaptive-v1-*`, `pb-meta-v1-*`, `pb-matbounds-v1-*`, `pb-occ-v1-*`).
- **Write-guard (`P0LAB09`, `format_revision = 9`):** Databases created or upgraded via `create_profile` / `set_profile` / `prepare_profile_copy` carry schema header `P0LAB09`, preventing older pre-0.3.0 writers (`P0LAB05`–`P0LAB08`) from opening them and silently staling production accelerators.
- **Backward compatibility:** PlyByte 0.3.0 opens, queries, verifies, and upgrades existing `P0LAB05`–`P0LAB08` databases cleanly (including via non-destructive `prepare_profile_copy`).
- **Fail-closed seals & research isolation:** Unknown future descriptor or occurrence layout versions return `Error::Unsupported` on open. Generation-mismatched seals are never trusted as membership proof and fall back safely to exact canonical replay. Historical `research-*` seals are strictly isolated and are **never** admitted as production profiles.
- **No physical format freeze before 1.0:** On-disk `.pb` layouts remain pre-1.0 and may evolve; preserve canonical JSONL exports (`plybyte export db.pb backup.jsonl`) for long-term archival and cross-version upgrades.

## Ecosystem Note: Bounded Deferral of Shared `pgnvault-core = 0.2.0` PGN Integration

Paired evaluation of `pgnvault-core = 0.2.0` vs `plybyte-core::pgn` over 5,000 annotated/variational games (`1.48 MB`, `96,000` mainline plies, 30 rotated paired blocks) measured substantial throughput potential (`14.89 ms` vs `68.94 ms` core lex/SAN read = `4.6×`; `8.90 ms` vs `49.29 ms` emitter write = `5.5×`), but surfaced four contract gaps against PlyByte's tested PGN specification:
1. `pgnvault-core 0.2.0` caps NAGs at `u8` (`$300` rejected), whereas `plybyte-core` preserves `u16` NAGs.
2. `pgnvault-core::san` rejects null moves (`--`) on read, whereas `plybyte-core` accepts `Move::NULL`.
3. `pgnvault-core` `ParseMode::Strict` accepts mismatched/duplicate move indicators (`2. e4 *`, `1... e4 *`, `1. 1. e4 *`), whereas `plybyte-core` enforces branch-local move-indicator validation and uses indicators to attach `{before}` comments.
4. `pgnvault-core::stream_visit::visit_pgn_reader` omits move-number callbacks needed for streaming `BufRead` parity.

Therefore, `plybyte-core::pgn` is retained unchanged for 0.3.0, and shared `pgnvault-core` adoption is explicitly deferred pending those upstream primitives.
