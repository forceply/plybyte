# CBVault 0.4 mandatory comparison

Pin: baseline.json. Source scope and capability decisions: ../../docs/cbvault-040-position-parity.md.

Run the hosted workflow cbvault-advanced-baseline.yml for independently verified 25k smoke and focused 100k/1M/3.41M scan measurements. Large focused runs without full independent oracle are diagnostic only. This is separate from the historical 0.3.0 native projection and sealed-index reports. Test-only Python chess==1.11.2 is independent of the production GigaChess implementation.

Candidate-neutral adapter convention (proposal for P3/P0 review): executable --database PATH --request JSON. Request fields query (cases.json item), limit (0=all IDs, 25=counted page), exact_total=true, workers, id_space=native_source_u64. Return JSON with query_id, complete, failed, matches, ordered ids (full or prefix), query_ns, workers, source_archive_sha256, mapping_sha256, source_revision, native_version, snapshot; optional replayed/candidates. Never synthesize IDs from count or approximate scope. Candidate identity manifest includes same provenance fields plus source_format, games, build_ns, physical_bytes. The runner compares full IDs and counted page against oracle-validated CBVault and alternates order over >=5 measured paired repetitions. Both return game IDs, not richer PlyByte hits or aggregates. The actual candidate must translate the neutral request to the shared core API and derive the mapping from import, not duplicate the matcher. It is not yet connected; do not report speedup.

Local test: python -m unittest -v test_oracle (run in this directory with chess==1.11.2). No proprietary data or full PGN in evidence. Do not publish packages or submit upstream issues.
