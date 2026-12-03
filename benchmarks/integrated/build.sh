#!/usr/bin/env bash
set -euo pipefail
mkdir -p "$RUNNER_TEMP/plybyte-duckdb"
curl --fail --location --retry 3 --connect-timeout 30 --max-time 180 https://github.com/duckdb/duckdb/releases/download/v1.4.2/libduckdb-linux-amd64.zip -o "$RUNNER_TEMP/plybyte-duckdb.zip"
echo "0a68e623cbdcfa06e10e1b5d6a3092d3fd3679f616008fb1a39b92e4a10d8f43  $RUNNER_TEMP/plybyte-duckdb.zip" | sha256sum -c
unzip -q "$RUNNER_TEMP/plybyte-duckdb.zip" libduckdb.so duckdb.h -d "$RUNNER_TEMP/plybyte-duckdb"
export DUCKDB_LIB_DIR="$RUNNER_TEMP/plybyte-duckdb"
export DUCKDB_INCLUDE_DIR="$DUCKDB_LIB_DIR"
export LD_LIBRARY_PATH="$DUCKDB_LIB_DIR"
rustup toolchain install 1.97.1 --profile minimal
export CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0
cargo +1.97.1 test --manifest-path research/transactional-storage/Cargo.toml --release --locked --features integration-lab,duckdb-engine --test integrated_conformance -- --nocapture | tee results/integration-conformance.txt
cargo +1.97.1 build --manifest-path research/transactional-storage/Cargo.toml --release --locked --features integration-lab,duckdb-engine --bin integrated_read
# Make the dynamic dependency available to the wrapper's subprocesses in the same CI step.
if [[ -n "${GITHUB_ENV:-}" ]]; then
  echo "LD_LIBRARY_PATH=$LD_LIBRARY_PATH" >> "$GITHUB_ENV"
fi
# The next command runs in this same CI step, so a wrapper sets the library path explicitly.
cat > research/transactional-storage/target/release/integrated-launch <<EOF
#!/usr/bin/env bash
export LD_LIBRARY_PATH="$LD_LIBRARY_PATH"
exec "$(pwd)/research/transactional-storage/target/release/integrated_read" "\$@"
EOF
chmod +x research/transactional-storage/target/release/integrated-launch
{ rustc +1.97.1 -vV; sha256sum research/transactional-storage/Cargo.lock research/transactional-storage/target/release/integrated_read "$DUCKDB_LIB_DIR/libduckdb.so"; } > results/integration-build.txt
