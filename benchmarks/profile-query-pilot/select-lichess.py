#!/usr/bin/env python3
"""Select the exact documented public CC0 Lichess 2013-01 comparison fixture."""
import argparse
import hashlib
import pathlib

FULL_SHA = "8963b6a1620a0e9c77e5515a0744ec133e86869487188af047bb0a74400dee37"
SELECTED_SHA = "406a41e5f17b597f2cbc0b87d445bcd7de4097514ab490541adffaebd79a6b58"

def sha(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()

def records(source):
    data = bytearray()
    for line in source:
        if line.startswith(b'[Event "') and data:
            yield bytes(data)
            data.clear()
        data.extend(line)
    if data:
        yield bytes(data)

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("decompressed_pgn", type=pathlib.Path)
    parser.add_argument("output", type=pathlib.Path)
    args = parser.parse_args()
    if sha(args.decompressed_pgn) != FULL_SHA:
        parser.error("expected immutable January 2013 source digest")
    if args.output.exists():
        parser.error("output already exists")
    kept = excluded = last = nbytes = 0
    digest = hashlib.sha256()
    with args.decompressed_pgn.open("rb") as source, args.output.open("xb") as output:
        for ordinal, record in enumerate(records(source), 1):
            if any((b"{" in line or b";" in line) and not line.startswith(b"[")
                   for line in record.splitlines()):
                excluded += 1
                continue
            output.write(record)
            digest.update(record)
            nbytes += len(record)
            last = ordinal
            kept += 1
            if kept == 50000:
                break
    if (kept, excluded, last, nbytes, digest.hexdigest()) != (
            50000, 241, 50241, 37857747, SELECTED_SHA):
        parser.error("selection failed; output must not be admitted for benchmark")
    print(f"selected={kept} last_ordinal={last} excluded={excluded} bytes={nbytes} sha256={SELECTED_SHA}")

if __name__ == "__main__":
    main()
