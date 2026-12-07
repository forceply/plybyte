# P0 evidence log

- 2d27f9e0fd0cb78eef961f4c7ff2066780d4fb03: initial contract v1, workload and benchmark record schemas.
- 7e713cb6e601879b5c08862afb398aebe975b78b: replay oracle, corpus verification, public CI. Benchmark laboratory run 47187092678 passed. Initial correctness run caught unnecessary Board clones.
- 4d494052828fc611d2ef4127245ca51399667cdf: fixed Clippy diagnostics and changed macOS runner label. Linux x86-64, Linux ARM64, Windows and four feature-boundary jobs passed. macOS runner was queued.
- 5807d2d1f926f57e981b65bd2b14963b9a33b569: ephemeral reference adapter, reusable lifecycle/recovery checks, direct CBVault projection. Local offline all-feature Clippy and 11 tests passed. OpenSpec 1.13.0 strict validation passed.
- Benchmark laboratory run 47188872428 passed: CBVault release smoke archive and all companion hashes verified; both CBH/2CBH yielded 25,000 games, 1,648,722 plies, identical projection SHA-256 d7b2bebad945cbe15f8d5c5eb98c38c1b34abe3491391bfee3253f79307576d2 (moves, keys, setup, names/event/site).
- Correctness PR run 47188884418: Linux x86-64, Linux ARM64, Windows and feature boundary jobs passed at inspection; macOS queued. Do not treat queued status as pass.

The harness self-comparison uses the same oracle executable on both sides and is not storage performance evidence. No physical backend selected, no durable crash tests on actual candidate engines yet, no full annotated corpus import. Public draft PR #1 tracks integration. All CI references are in https://github.com/forceply/plybyte/actions.
