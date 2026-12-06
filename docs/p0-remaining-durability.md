# Remaining native durability gates

Based on consolidated 58cc8cd. Hosted qualification only: six independent
sequential legacy writer controls against the exact qualified 0.1.0
revision f3b60721e205c79c06a03563a09ba67d297d1cfd, plus Linux ENOSPC
on a private 8 MiB tmpfs with a 64 MiB map. The legacy process uses
ordinary public deletion, verify and compact commands; new handles
recover the original persisted receipt and retry without incrementing
the generation. No simultaneous legacy/new access is attempted, nor
is backwards parsing of the new receipt API claimed. The ENOSPC test
requires an actual operating-system space error, closes the failed
environment and verifies the original committed prefix and absent
receipt. Not a real-device power-loss test; no disk filling on aiserver.

Results are pending. Keep the already running consolidated qualification
unaffected; do not adopt a result before reviewing its evidence.

Initial filesystem run 47592645959 returned official MDB_SHORT_WRITE
(-30772), currently presented by Heed as an unknown OS error. The test
initially required ENOSPC only, so it failed before checking recovery.
The corrected harness accepts this specific native error only with
independent measured exhaustion (less than one native page available).
It still requires exact durable state, record verification and an
absent receipt after reopen. Do not interpret a generic I/O error as
proof of filesystem exhaustion.
