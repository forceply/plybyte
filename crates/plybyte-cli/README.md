# plybyte-cli

Native command-line executable (`plybyte`) distributed as six platform archives (Linux, macOS, Windows on x64 and ARM64) or built from source with `cargo build --locked --release --manifest-path crates/plybyte-cli/Cargo.toml`. This standalone 0.4.0 workspace consumes published PlyByte 0.4.0 and CBVault 0.10.0 through one coherent GigaChess 0.6.1 / PgnVault 0.4.1 / ChessDB 0.5.0 registry graph. Direct ChessBase (`CBH`/`2CBH`) import is enabled by default. The library-only v0.4.0 release remains unchanged; platform CLI archives are qualified separately.

Pre-1.0 `.pbyte` format (`PBYTE030`, format revision `1`, index version `1`): no physical-format stability promise before 1.0. Keep canonical JSONL backups (`plybyte export masters.pbyte backup.jsonl`).

## Storage profiles and usage

```sh
plybyte create masters.pbyte
plybyte import masters.pbyte masters.pgn
plybyte profile masters.pbyte
plybyte profile masters.pbyte extended
plybyte prepare-profile-copy masters.pbyte archive.pbyte compact
plybyte search masters.pbyte --player Alpha --date 2020-2026 --elo 2400-2800 --limit 25 --count
plybyte fragment masters.pbyte Pe4 1 40 25
plybyte opening masters.pbyte
plybyte export masters.pbyte backup.jsonl
```

Profiles: `compact`, `balanced` (default), `extended` (with optional `--material-bounds`). All profiles use `.pbyte` and produce identical query, opening, and export results.
