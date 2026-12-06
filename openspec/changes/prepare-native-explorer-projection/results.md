# Native projection experiment

Base qualified pagination revision ba7376e3cde682872482d46da3418f7e0c31952d. Linux x86-64, native dev profile, Rust 1.97.1, debug info disabled. Same verified P7 synthetic 100k Reference database and snapshot as pagination probe, corpus SHA-256 aa9058ce697618d825052acff0b43cbeb18c1fc11e2e9547307f3b2763bb8560.

Both arms use the same prepared canonical exact matcher through borrowed mainline words. The owned arm also decodes full records, deliberately isolating the incremental cost of owned-record decoding; it is NOT a measurement of the original application explorer or a claim of complete parity. The projected arm reads only numeric record facts and eligible mainlines, materializing only 50 ranked headers. Hit IDs, ply and continuation feed a streaming digest; per-color rating sums/counts, scored outcome counts, terminal hits and selected rank windows/headers are compared for equality. Both arms use the same experimental rank policy (average rating, stronger player, date, ID) and optional rating/year filters. Four interleaved repetitions per arm, after an untimed reference. All result comparisons passed.

| Position | Filtered | Matches | Owned ms | Projected ms | Speedup |
|---|---|---:|---:|---:|---:|
| root | False | 100000 | 3270.951 | 1219.039 | 2.68 |
| root | True | 15625 | 2679.357 | 590.809 | 4.54 |
| e4 | False | 25000 | 4049.289 | 1934.684 | 2.09 |
| e4 | True | 3875 | 3016.485 | 753.480 | 4.00 |

Native preview 24/24 passed locally: projection equality on Compact/Personal/Reference, callback error and cancellation, borrowed exact initial/deeper/terminal/no-hit occurrences against the existing indexed page. A mistaken terminal fixture FEN in the first test run was corrected; it had no terminal hit.

## Application adoption boundary

P7 can call visit_record_headers in the authoritative Rust owner, preserve existing eligibility/filter/ranking policies, and use mainline(id) plus a prepared MainlineMatcher for candidate continuations. Keep full header reads to selected final ranked rows. Aggregate by canonical continuation word and convert to SAN/UCI once per distinct move where this preserves the established wire semantics; unscored and terminal cases remain distinct. The snapshot-bound first_mainline_occurrence entry observes linked cancellation. Existing application variant/ply-limit and source identity validation still apply; do not silently change Chess960 behavior. Keep the public MCP and desktop projections identical.

The current API adds no dependency on application-private types and makes no change to physical format. Coordinate with P0 before moving it to the shared native contracts and with P7 before changing the practical dependency. Full application-level parity against BBDB/BBRB, including rating and year ranges, unknown values, rank orders, offsets, SAN/UCI and source identities, requires a separate owner-harness comparison. No production migration or release.
