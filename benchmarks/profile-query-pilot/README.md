# Released PlyByte 0.4.0 profile diagnostic pilot

This is a **correctness-gated diagnostic screen, not a paired speed ranking**. The initial PlyBridge comparison created PlyByte Compact (no packed metadata/hybrid position postings). We re-ran the exact public/synthetic logical inputs using the released PlyByte CLI to create fresh Compact, Balanced, Extended and Balanced+material-bounds databases. Build/import settings were the standalone CLI's same 128-record batch and durability policy for every profile, not the original PlyBridge writer. Native read/source and complete query verification used the same exact cached PlyBridge CLI (outside the timed query or full-read trials). Each arm independently verified native records and index, logical readback SHA, all six complete query memberships, and explorer aggregate. All 12 arms qualified. No protected input, database or raw fixture was committed.

## Reproduce on Linux x86-64

1. Use [official standalone CLI 0.4.0 release](https://github.com/forceply/plybyte/releases/tag/cli-v0.4.0); verify ZIP and extracted binary independently against `SHA256SUMS` and `CLI-RELEASE-MANIFEST.json`. Manifest source revision `2de8a9d1ba993e15b3a4c4efbc4b42c5cde5abea`, hosted [qualification 52612931864](https://github.com/forceply/plybyte/actions/runs/52612931864) succeeded. ZIP SHA-256 `beb613fc2f8bc10bcd79d49775592d61c01e91584512fda9698b4170f8b73a40`; executable SHA-256 `48fb09077b2bfa5f6fb71b0169b5e15b78ba03e1f43876a710b8c7c97b5cfdfb`. Actual `--version` and `contract` returned 0.4.0, semantic contract v1, format/index 1, LMDB1.0.3.
2. Use exact [PlyBridge source 14965387ed1](https://github.com/forceply/plybridge/commit/14965387ed1b9d67566c9ea2f172d53803d3459f) (tree `0494a8ce01c0e7ac58f9c15b41576e5fdeb0700f`), its locked dependencies and optimized CLI build, e.g. `cargo build --release --locked -p plybridge-cli` from that checkout. The measured executable SHA is `fc46c3f9d64df7194482c7c59b625e8751ec284a5018e413cc69b973c03b438d`; a local rebuild may differ in binary bytes. Pass `--rebuilt-bridge-sha256` with the actual independently checked SHA if rebuilt from exact source; the harness distinguishes this from exact measured executable, and explicitly records caller source attestation, not a claim of reproducible binary identity.
3. Generate synthetic authored source(s), using new empty output paths:

   ```sh
   python3 generate-authored.py smoke --records 12
   python3 generate-authored.py authored --records 100000
   ```

   These are deterministic legal standard-start games using original authored templates, not a realistic distribution or scale extrapolation. The generator records independent expected counts, ordinal membership SHA and SAN/result buckets. Source hashes are in `expected.json`.

4. For the real sample use official [Lichess Open Database](https://database.lichess.org/) January 2013 [standard rated archive](https://database.lichess.org/standard/lichess_db_standard_rated_2013-01.pgn.zst), CC0. Decompress locally without altering bytes (decompressed SHA-256 `8963b6a1620a0e9c77e5515a0744ec133e86869487188af047bb0a74400dee37`, length 92,811,021). Run `python3 select-lichess.py full.pgn selected.pgn`. It preserves the first 50,000 complete records without a non-header line containing `{` or `;`, in source order. Excluded 241 before last retained ordinal 50,241; output 37,857,747 bytes, SHA-256 `406a41e5f17b597f2cbc0b87d445bcd7de4097514ab490541adffaebd79a6b58`. This is a **comment-free derived subset**, not a random sample, and does not establish that NAGs are absent. No original sample is embedded. The strict import and independent parser verification remain authoritative; the selector just reproduces these exact known bytes.
5. Run the Linux-oriented guarded harness serially, with no simultaneous builds/benchmarks and enough storage. It writes a new results directory, creates each database under its own disposable scratch directory, checks the original source hash both times, retains stage receipts and raw trial observations. Requires at least 3 GiB free on scratch volume before each arm, stops below 2 GiB or above observed 1 GiB scratch budget, bounds each child to 600s. This is a polling guard, not a filesystem quota. Example:

   ```sh
   python3 run-profile-pilot.py authored --source authored/source.pgn \
     --cli /path/to/verified/plybyte --plybridge /path/to/verified/plybridge \
     --scratch-parent /path/to/existing/scratch --out results-authored --runs 3
   ```

   Repeat with `smoke` or `real` and their corresponding immutable sources. Optional repeated `--profile` selects named arms. Do not use Python optimized mode. The source and output paths are provided locally; publishing raw output files is not required. Never interpret an invalid, cancelled or incomplete arm as a speed result.

## Results and next steps

`expected.json` contains only input hashes, exact public/synthetic query settings, expected counts and proof digests traced to pre-existing same-corpus receipts. `screen-evidence.json` preserves measured raw count/first-page/full-read samples, profile table bytes, build time, child peak RSS, index coverage indicators and stage timing. It retains source/receipt hashes and no local paths. The separate local qualification logs contain the full verifier output; they are not distributed here.

Native count/statistics medians (milliseconds), independently warmed three-trial screen at 100K/50K:

| Corpus/profile | Player either colour | Year | Position after e4 | Queenless | Player + position | Explorer |
|---|---:|---:|---:|---:|---:|---:|
| 100K Compact | 132.54 | 27.52 | 88.96 | 502.68 | 139.59 | 108.43 |
| 100K Balanced | 106.90 | 0.050 | 0.033 | 456.70 | 213.90 | 49.28 |
| 100K Extended | 181.11 | 0.049 | 0.041 | 492.24 | 161.10 | 33.32 |
| 100K Balanced+material | 143.54 | 0.036 | 0.022 | 78.78 | 159.65 | 33.77 |
| 50K Compact | 235.53 | 19.75 | 96.05 | 1203.31 | 329.73 | 326.67 |
| 50K Balanced | 274.09 | 0.069 | 0.024 | 675.22 | 145.71 | 18.32 |
| 50K Extended | 187.67 | 0.008 | 0.027 | 601.12 | 188.51 | 24.43 |
| 50K Balanced+material | 346.12 | 0.052 | 0.020 | 537.71 | 291.59 | 136.15 |

50K year-at-least-2013 case matches zero (UTC date is not equivalent to supported canonical PGN Date fact); it is not representative of all year workloads. The current comparisons are unpaired diagnostic timings, not claims of significance, regression, universal superiority or release acceptance. Cost in build time and storage is explicit: authored Compact 6.16s/12.10MB vs Balanced 32.92s/30.16MB and Extended 126.50s/31.71MB; real Compact 7.78s/30.08MB vs Balanced 54.58s/64.46MB and Extended 103.53s/64.71MB. Material-bound profile has different cost/benefit in synthetic vs dense real case. No default changes follow automatically.

The strongest next implementation candidate remains the same-name folded exact either-colour query (and safe positive-AND candidate pruning): the indexed profile's position/year workload improves but player OR still costs a scan, so compare a guarded index-union prototype against exact same-snapshot controls and independent semantic oracles. See [OpenSpec](../../openspec/changes/qualify-native-profile-query-workflows/design.md). No runtime optimization was implemented or promoted by this diagnostic screen.
