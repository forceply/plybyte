#!/usr/bin/env bash
set -euo pipefail
export LD_LIBRARY_PATH="$RUNNER_TEMP/plybyte-duckdb"
bin="$PWD/research/transactional-storage/target/release"
root="$RUNNER_TEMP/plybyte-recovery"
mkdir -p "$root"
{
for e in sqlite-optimized redb lmdb duckdb; do
    timeout 120 "$bin/lifecycle" "$e" "$root/lifecycle-$e"
    timeout 120 "$bin/recovery" "$e" "$root/recovery-$e"
    timeout 120 "$bin/native_snapshot" "$e" "$root/native-$e"
    timeout 120 "$bin/index_check" "$e" "$root/index-$e"
    timeout 120 "$bin/publication" "$e" "$root/publication-$e"
done
} 2>&1 | tee results/integration-recovery.txt
# Use only an isolated, capacity-limited hosted runner mount; never host root.
ulimit -c 0
mountpoint="$root/volume"
mkdir "$mountpoint"
{
for e in sqlite-optimized redb lmdb duckdb; do
    sudo mount -t tmpfs -o size=48m,mode=1777 tmpfs "$mountpoint"
    trap 'sudo umount "$mountpoint"' EXIT
    "$bin/recovery" "$e" "$mountpoint/db" space-init
    set +e
    timeout 120 "$bin/recovery" "$e" "$mountpoint/db" space-write
    rc=$?
    set -e
    if [[ "$rc" == 0 || "$rc" == 124 ]]; then echo "$e: fault did not occur or hung"; exit 1; fi
    "$bin/recovery" "$e" "$mountpoint/db" space-check
    sudo umount "$mountpoint"
    trap - EXIT
done
} 2>&1 | tee results/integration-enospc.txt
