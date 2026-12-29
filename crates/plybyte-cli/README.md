# plybyte-cli

Native command-line executable (`plybyte`) distributed as six platform archives (Linux, macOS, Windows on x64 and ARM64) or built from source with `cargo build --locked --release --manifest-path crates/plybyte-cli/Cargo.toml`. This standalone workspace remains on the qualified 0.3.0 graph until the new CBVault version is qualified. Direct ChessBase (`CBH`/`2CBH`) import via `cbvault 0.9.1` is enabled by default.

Pre-1.0 0.3.0 `.pbyte` format (`PBYTE030`, format revision `1`, index version `1`): no physical-format stability promise before 1.0. Keep canonical JSONL backups (`plybyte export masters.pbyte backup.jsonl`).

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
