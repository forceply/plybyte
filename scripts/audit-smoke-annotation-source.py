#!/usr/bin/env python3
"""Independent framing/inventory audit of the frozen public smoke corpus.

Scope: observed annotation types only, not a replacement format decoder.
Reads header offsets and annotation frames directly; never calls CBVault.
Unknown types or malformed frames fail closed.
"""
import collections
import json
import pathlib
import sys

def integer(data, offset, width, endian, signed=False):
    if offset < 0 or offset + width > len(data):
        raise ValueError("truncated field")
    return int.from_bytes(data[offset:offset+width], endian, signed=signed)

def classic_items(data, offset, game_id):
    if not offset:
        return []
    if integer(data, offset, 3, "big") != game_id or data[offset+3:offset+7] != b"\x01\x00\x0e\x0e":
        raise ValueError("invalid classic annotation header")
    count = integer(data, offset+7, 3, "big") - 1
    size = integer(data, offset+10, 4, "big")
    if size < 14 or offset+size > len(data):
        raise ValueError("invalid classic annotation length")
    end = offset+size
    at = offset+14
    result = []
    while at < end:
        pos = integer(data, at, 3, "big", True)
        code = integer(data, at+3, 1, "big")
        size = integer(data, at+4, 2, "big")
        if pos < -1 or size < 6 or at+size > end:
            raise ValueError("invalid classic annotation item")
        result.append((pos, code, data[at+6:at+size]))
        at += size
    if len(result) != count:
        raise ValueError("classic annotation count mismatch")
    return result

def modern_items(data, offset):
    if not offset:
        return []
    if data[offset:offset+8] != bytes.fromhex("8877665544332211"):
        raise ValueError("invalid modern annotation magic")
    a = integer(data, offset+8, 4, "little")
    b = integer(data, offset+12, 4, "little")
    total = 34+a+b
    if offset+total > len(data) or integer(data, offset+total-8, 8, "little") != total:
        raise ValueError("invalid modern annotation frame length")
    if integer(data, offset+24, 2, "little") != 0x2000:
        raise ValueError("not an annotation frame")
    content = data[offset+26:offset+26+a]
    if not content:
        return []
    at = 0
    result = []
    while True:
        pos = integer(content, at, 4, "little", True)
        at += 4
        if pos == 0x7fffffff:
            if at != len(content):
                raise ValueError("trailing annotation bytes")
            return result
        count = integer(content, at, 4, "little", True)
        at += 4
        if pos < -1 or count < 0:
            raise ValueError("invalid position block")
        for _ in range(count):
            code = integer(content, at, 2, "little")
            at += 2
            start = at
            if code in (2, 0x82):
                size = 8 + integer(content, at+4, 4, "little")
            elif code in (4, 5):
                size = 4 + integer(content, at, 4, "little")
            elif code in (3, 0x24, 0x27):
                size = {3:3, 0x24:38, 0x27:2}[code]
            else:
                raise ValueError(f"unqualified smoke annotation code {code}")
            at += size
            if at > len(content):
                raise ValueError("truncated modern annotation")
            result.append((pos, code, content[start:at]))

def audit(stem, modern):
    stem = pathlib.Path(stem)
    suffix = ".2cbh" if modern else ".cbh"
    h = pathlib.Path(str(stem)+suffix).read_bytes()
    data = pathlib.Path(str(stem)+(".2cba" if modern else ".cba")).read_bytes()
    stride = 192 if modern else 46
    if len(h)%stride:
        raise ValueError("partial header record")
    counts = collections.Counter()
    payloads39 = collections.Counter()
    positions39 = collections.Counter()
    games = 0
    for game_id in range(1,len(h)//stride):
        row = h[game_id*stride:(game_id+1)*stride]
        if modern:
            if row[2] != 1 or row[0]&0x82:
                continue
            items = modern_items(data, integer(row,16,8,"little"))
        else:
            if row[0]&0x83 != 1:
                continue
            items = classic_items(data, integer(row,5,4,"big"),game_id)
        games += 1
        for pos, code, payload in items:
            counts[code] += 1
            if code == 39:
                payloads39[payload.hex()] += 1
                positions39["record" if pos == -1 else "move"] += 1
    return {"games":games,"items":sum(counts.values()),"codes":dict(sorted(counts.items())),
            "code39_payloads":dict(sorted(payloads39.items())),
            "code39_attachments":dict(positions39)}

if __name__ == "__main__":
    stem = sys.argv[1]
    print(json.dumps({"cbh":audit(stem,False),"2cbh":audit(stem,True)},indent=2))

