#!/usr/bin/env bash
# The original cross-engine research matrix does not execute the present
# production native engine. Run its original source, fixtures and oracle
# without recreating retired experimental crates in the public workspace.
set -euo pipefail
root="$PWD"
history=4ed9b9eb65ba18923346958c965ab2ca75016e76
work="$RUNNER_TEMP/plybyte-historical-source"
export RUNNER_TEMP="$RUNNER_TEMP/plybyte-historical-run"
mkdir -p "$RUNNER_TEMP" "$root/results/historical-lab"
git fetch --no-tags --depth=1 origin "$history"
git worktree add --detach "$work" "$history"
trap 'rc=$?; if [ -d "$work/results" ]; then cp -r "$work/results/." "$root/results/historical-lab/"; fi; if [ -d "$RUNNER_TEMP/plybyte-integrated" ]; then mkdir -p "$root/results/historical-lab/integrated"; find "$RUNNER_TEMP/plybyte-integrated" -maxdepth 1 -type f -name "*.json" -exec cp {} "$root/results/historical-lab/integrated/" \;; fi; exit "$rc"' EXIT
test "$(git -C "$work" rev-parse HEAD)" = "$history"
for file in registrations.json registrations-rich.json registrations-standard.json; do
  cmp "$root/benchmarks/integrated/$file" "$work/benchmarks/integrated/$file"
done
cd "$work"
mkdir -p results
printf '%s\n' "$history" > results/historical-source-revision.txt
python3 scripts/verify-corpus.py "$TIER" "$RUNNER_TEMP/plybyte-corpus"
cargo +1.88.0 build --release --locked -p plybyte --features cbvault --example canonical_prepare
python3 scripts/prepare-canonical.py target/release/examples/canonical_prepare "$TIER" "$RUNNER_TEMP/plybyte-corpus/native" "$RUNNER_TEMP/plybyte-canonical" > results/canonical-identity.json
cargo +1.88.0 build --release --locked -p plybyte-conformance --example oracle_stream
if [ "$TIER" = smoke ]; then
  cargo +1.88.0 build --release --locked -p plybyte-conformance --example oracle_plan
  python3 scripts/build-workload-plan.py target/release/examples/oracle_plan "$RUNNER_TEMP/plybyte-canonical" results/workload-plan.json
fi
if [ "$TIER" = standard ]; then
  python3 scripts/build-streaming-plan.py target/release/examples/oracle_stream "$RUNNER_TEMP/plybyte-canonical" results/streaming-workload-plan.json metadata-complex
else
  python3 scripts/build-streaming-plan.py target/release/examples/oracle_stream "$RUNNER_TEMP/plybyte-canonical" results/streaming-workload-plan.json
fi
if [ "$TIER" = smoke ]; then cmp results/workload-plan.json results/streaming-workload-plan.json; fi
bash benchmarks/integrated/build.sh
registry=benchmarks/integrated/registrations.json
if [ "$TIER" = rich ]; then registry=benchmarks/integrated/registrations-rich.json; fi
if [ "$TIER" = standard ]; then registry=benchmarks/integrated/registrations-standard.json; fi
python3 scripts/run-integrated.py --plan results/streaming-workload-plan.json --corpus "$RUNNER_TEMP/plybyte-canonical/games.jsonl" --registrations "$registry" --output "$RUNNER_TEMP/plybyte-integrated"
if [ "$TIER" = smoke ]; then bash benchmarks/integrated/recovery.sh; fi
