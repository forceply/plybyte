## Tasks
- [x] Select independent production track and defined milestones; no storage reselection.
- [x] Verify new optional-index presets at 25k/100k/1M with complete file sizes, import and query measurements (47346489870; all three jobs passed).
- [x] Extract selected native modules into preview package; default dependency graph excludes alternate storage engines.
- [x] Implement public create/open/read/transaction/edit/import/export using qualified native code.
- [x] Implement exact/advanced/metadata/aggregate public entry points and optional acceleration fallback; official local eight-combination test passed.
- [x] Implement CLI and preview application commands in installed-language test adapters.
- [x] Complete initial external Rust, CLI, installed Python/JS and six-platform verification (47346489918, 47346489596).
- [x] Complete staged-copy, concurrent reader/writer and cancellation regression tests on six installed Rust targets (47352222800).
- [x] Repeat installed Python/JS physical interoperability matrix after interrupted e8be002 run: dda7cce run 47556366393, all 19 jobs passed.
- [x] Pin official LMDB 1.0.3 with direct native dependency and source/license provenance; locally exercised on Linux x64.
- [x] Complete preview-scoped dependency distribution, symbol export isolation, sustained mixed workload, dictionary and resource lifecycle (47563513373, 47563513390, 47558289284, 47563513321; simultaneous old-runtime Windows DLL and macOS Node injection not asserted).
- [x] Bounded opening aggregate feasibility screen on verified 25k corpus, four cutoffs; 47541795331.
- [x] Qualify deliberate late repetitions against complete replay (47542204430).
- [x] Implement optional native opening aggregates, variable-length codec, transactional maintenance, generation seal and fallback (dda7cce).
- [x] Opening-cache native public tests on all six platforms (47556366274, 47557131663); general correctness passed (47556366372).
- [x] 100k staged Reference construction and multiprocess snapshot/workload (47557131717 rich, 47557131713 rich).
- [x] Finish corrected 25k/100k multiprocess workloads, million-game staged construction, opening-cache binding commands and cross-platform distribution audit (47558289284, 47557131717, 47558289311).
- [x] Resolve missing dependency notice texts against retained upstream revisions; verify prior inventories and local CLI inventory.
- [x] Implement expanded application-facing transport and verify its file imports, advanced search and mutation operations on Linux x64/ARM64 and both macOS targets (bba3cb4, 47562494691; Windows checkout notice-byte failure).
- [x] Complete final six-platform rebuilt packages, resource limits, and application transport qualification (f3b6072, 47563513373, 47563513390, 47563513409).
- [x] Complete production opening-only footprint comparison, isolated construction stages and paired smoke measurements (47573602910; all three jobs passed).
- [x] Prepare pinned Rust integration handoff, installation examples and recovery guidance.
- [x] Document and preserve the separate owner-approval gate before publication or stable format identifiers; no approval presumed or publication performed. See docs/native-preview-owner-checklist.md.

## Completion boundary
The implementation and qualification gates for internal developer-preview
evaluation are complete. The specification explicitly separates owner
approval for publication and permanent format adoption. The public owned
record API and scoped snapshot access use borrowed native data internally;
a public mapped borrowed-record/variation interface is deferred to
practical application evaluation (documented in the handoff). Async
import progress, stronger cross-process admission, online map resize,
and final convergence are not claimed as preview capabilities. Windows
old-runtime DLL coexistence and macOS Node injection are not asserted;
native dynamic export isolation passed on all six targets. No package
publication, production migration or permanent format freeze.
