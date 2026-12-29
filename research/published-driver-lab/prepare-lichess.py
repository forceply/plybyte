"""Exact bounded prefix of the official CC0 Lichess February 2017 export."""
import hashlib
import json
import pathlib
import subprocess
import sys

archive, dest, limit, receipt = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]), int(sys.argv[3]), pathlib.Path(sys.argv[4])
assert 1 <= limit <= 10_000_000
expected = "0d85d1c1ca6782fa3fae4aa2016835c0b60d51162aa84e6bfff8e4cb4af6285b"
with archive.open("rb") as f:
    assert hashlib.file_digest(f, "sha256").hexdigest() == expected
proc = subprocess.Popen(["zstd", "-dc", str(archive)], stdout=subprocess.PIPE)
assert proc.stdout is not None
count = 0
written = 0
digest = hashlib.sha256()
with dest.open("xb", buffering=1024 * 1024) as out:
    for line in proc.stdout:
        if line.startswith(b"[Event "):
            count += 1
        if 1 <= count <= limit:
            out.write(line)
            digest.update(line)
            written += len(line)
assert proc.wait() == 0 and count == 10_194_939, count
assert written > 0
receipt.write_text(json.dumps({
    "source": "https://database.lichess.org/standard/lichess_db_standard_rated_2017-02.pgn.zst",
    "source_sha256": expected,
    "official_month_games": count,
    "selected_first_games": limit,
    "selected_bytes": written,
    "selected_sha256": digest.hexdigest(),
    "license": "CC0; unfiltered exact first N records; one Event tag at beginning of each source game"
}, indent=2) + "\n")
