## Decisions
Keep official LMDB 1.0.3 and Heed3 0.22.1. The release-only support package
names and Cargo aliases are temporary packaging bridges, not independent
drivers. Retain upstream licenses and original native hashes. The release
graph excludes alternate storage engines and unpublished conformance code.
Release lockfiles are explicit. The single npm tarball contains all six
native targets; Python wheels use a common public module name. Registry
availability and proposed metadata require owner review.
Rehearsal is read-only. Publication requires a successful manual rehearsal
on the exact SHA, explicit confirmation, an enabled owner-controlled
repository variable and protected environment. The default branch must
contain the workflow before use; no merge is authorized in this change.
See release/README.md for the complete owner procedure.
