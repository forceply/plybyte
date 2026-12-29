# Published .pbyte format compatibility

This qualification replaces the obsolete pre-release .pb writer test that was intentionally removed in the clean-slate .pbyte transition. It does not restore or promise .pb compatibility.

The writer uses the actual published 0.3.0 crates and the coherent old CLI dependency graph. The reader uses the candidate 0.4.0 workspace and its exact root registry dependency identities. Each has its own Cargo manifest/lock and executable. No simultaneous old/new nominal types, patches or parser conversions.

For each Compact, Balanced and Extended profile, the writer creates an annotated synthetic database, commits an idempotent receipt, deletes a record, configures opening cache, and captures full ordered typed records, snapshot, verified count and continuation cursor. The candidate reads these before mutation, retries the original receipt without new effects, rejects conflicting replay and cancellation, commits new receipt and mutations, invalidates stale cursor, and verifies compact-copy and original-file reopening. It rejects the obsolete .pb extension. Explicit success markers for each executable/profile are mandatory; a zero-test command cannot green the gate.
