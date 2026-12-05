## Provenance and API
OpenLDAP authoritative tag object 78c43e3680c19fd2d3096ca4d8a79a9788b162e5,
peeled commit a2a8fb6c51ecbabae051ed2bf0c0230cc3bf9e5a. CHANGES lists
ITS#10655 mdb_txn_commit2. MDB_TXN_KEEP retains transaction on commit
failure; MDB_TXN_PREPARE prepares. Current Heed3 uses mdb_txn_commit
and consumes the transaction. Do not switch to commit2 or change
ownership/error behavior. Review header documentation discrepancy
about failure with flags=0 versus KEEP; not relevant to current API.

Source files acquired from official repository, six original hashes
match P6 independently; retained under benchmark upstream/1.0.4.
Separate manifest prevents alteration of historical qualification matrix.
Candidate CI substitutes byte-identical native files only in checkout
and changes version guards for that run. Native production stays 1.0.3.
No checksum/remap feature activation, no native reliability patch queue.

Gates: generated bindings and existing Heed wrapper compile six targets;
ordinary tests, two-version read/write/compact physical interchange,
durability fault tests, no material workflow regression, license and
symbol audit. Explicit adoption review; not a release announcement.
