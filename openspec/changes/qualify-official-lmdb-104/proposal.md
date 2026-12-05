# Qualify official LMDB 1.0.4 independently

## Why
Authoritative OpenLDAP tag LMDB_1.0.4 was released 2026-12-04.
The current production baseline remains official 1.0.3 with Heed3
and normal checksum-free 4KiB mapping.

## What Changes
Retain pristine release sources and hashes, qualify isolated candidate
builds and two-version exchange. Do not modify production vendor tree
or adopt P6 experimental patches. Upgrade only after separate review.
