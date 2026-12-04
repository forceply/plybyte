# Experimental integration maintenance

Current pinned comparison:
- CBVault production 09326bbcd8232ac766ff0d5530d38267db956930.
- CBVault experiment 97ef83047bb7cc6bd5b93c3fc0ffe13b61115f9b.
- PlyByte production P0 integration 8b8770be47d625bb71aba99cad1a67d674c82390.
- Both experimental native packages pin the same unpublished Git dependency:
  0a3a2dfdd2c34e6e38ed1ec321d0fee85d0dec45.
- Candidate PlyByte revision is recorded by CI, not a moving benchmark input.
- Initial sync: 0 conflicts with CBVault main; source extraction required
  manual reconciliation of rustfmt-normalized source verification, not a
  conflict with contributor code. Production P0 advanced evidence merged
  separately. Actual native APIs still experimental.

The pinned job builds all native arms, uses exact public corpus and logical
hashes, and compares full IDs and occurrence digests to the previous
independent Python oracle. CBVault shared-active is an explicitly compiled
benchmark alternative, not an ordinary user option. Record allocation
requests and capacity from the visitor width probe; /usr/bin/time RSS
includes mapped pages, not allocator live bytes. Native timings exclude
external process startup; result construction included.

The evolving matrix resolves the current production and convergence
branch heads at invocation, records exact SHAs, runs native tests for
both and the pinned cross-library consumer. If current convergence
CBVault differs from the consumer pin, fail explicitly and update the
pin through a reviewed synchronization commit; never silently test a
different pair. Workflow executes on experiment pushes and manual
dispatch. Scheduled default-branch GitHub workflows would require a
production change, so no automated scheduled merge or branch rewrite.
Trigger manual sync checks on ordinary upstream advances; record
conflicts/effort and source pins in this file. Keep branch isolated
until owner approves readiness; no publishing.

Current limitation: full metadata query nominal convergence, shared
native occurrence output in CBVault, unified public ID decision and
complete borrowed game/header interfaces remain subsequent incremental
changes. No full API adoption claimed.

CBVault 5654396 is the compatibility head: docs-only standalone naming fix; the native benchmark remains pinned to code-identical 97ef830.
