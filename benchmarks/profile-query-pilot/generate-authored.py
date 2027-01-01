#!/usr/bin/env python3
"""Deterministic authored PGN fixture; never real game data or a scale extrapolation."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import struct

# First six mainlines are the previously qualified synthetic portable corpus,
# with annotations/variations omitted. Additional lines are original authored
# legal standard-start mainlines, including queen exchanges and endgame-like
# material. Sizes and memberships are known by construction.
TEMPLATES = (
    ("e4", False, "e5", "1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6 5. O-O Be7 6. Re1 b5 7. Bb3 d6 8. c3 O-O"),
    ("d4", False, "d5", "1. d4 d5 2. c4 e6 3. Nc3 Nf6 4. Bg5 Be7 5. e3 O-O 6. Nf3 h6 7. Bh4 b6 8. cxd5 exd5"),
    ("c4", False, "e5", "1. c4 e5 2. Nc3 Nf6 3. g3 d5 4. cxd5 Nxd5 5. Bg2 Nb6 6. Nf3 Nc6 7. O-O Be7"),
    ("Nf3", False, "d5", "1. Nf3 d5 2. g3 Nf6 3. Bg2 g6 4. O-O Bg7 5. d3 O-O 6. Nbd2 c5 7. e4 Nc6"),
    ("e4", False, "c5", "1. e4 c5 2. Nf3 d6 3. d4 cxd4 4. Nxd4 Nf6 5. Nc3 a6 6. Be3 e5 7. Nb3 Be7 8. f3 O-O"),
    ("e4", False, "e6", "1. e4 e6 2. d4 d5 3. Nc3 Nf6 4. e5 Nfd7 5. f4 c5 6. Nf3 Nc6 7. Be3 cxd4 8. Nxd4 Bc5"),
    ("d4", True, "d5", "1. d4 d5 2. c4 dxc4 3. Qa4+ Qd7 4. Qxd7+ Bxd7 5. e3 b5 6. a4 c6 7. axb5 cxb5"),
    ("e4", True, "d5", "1. e4 d5 2. exd5 Qxd5 3. Nc3 Qe5+ 4. Qe2 Qxe2+ 5. Bxe2 Nc6 6. Nf3 Bf5 7. d3 O-O-O"),
    ("e4", False, "e5", "1. e4 e5 2. Nf3 Nc6 3. Bc4 Bc5 4. c3 Nf6 5. d4 exd4 6. cxd4 Bb4+ 7. Nc3 Nxe4 8. O-O Bxc3 9. d5 Bf6"),
    ("d4", False, "Nf6", "1. d4 Nf6 2. c4 g6 3. Nc3 Bg7 4. e4 d6 5. Nf3 O-O 6. Be2 e5 7. O-O Nc6 8. d5 Ne7"),
    ("e4", False, "c6", "1. e4 c6 2. d4 d5 3. Nc3 dxe4 4. Nxe4 Bf5 5. Ng3 Bg6 6. h4 h6 7. Nf3 Nd7 8. h5 Bh7"),
    ("d4", False, "d5", "1. d4 d5 2. c4 c6 3. Nf3 Nf6 4. Nc3 dxc4 5. a4 Bf5 6. e3 e6 7. Bxc4 Bb4 8. O-O O-O"),
)
RESULTS = ("1-0", "0-1", "1/2-1/2")
PLAYER = "Player000"
YEAR = 2000
POSITION_FEN = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1"
OPERATIONS = (
    "Player (either colour, folded exact name)", "Year at or after given year",
    "Exact position (mainline)", "Queenless material (both sides, mainline)",
    "Player AND exact position", "Opening explorer (first mainline occurrence)",
)

def generate(out: Path, count: int):
    out.mkdir(parents=False)
    pgn = out / "source.pgn"
    source_hash = hashlib.sha256()
    memberships = [hashlib.sha256() for _ in OPERATIONS[:-1]]
    membership_counts = [0] * len(OPERATIONS)
    template_counts, result_counts, explorer_counts = Counter(), Counter(), Counter()
    # Use an order-preserving stream. Header data deliberately varies without
    # introducing unsupported custom tags or opaque annotation payloads.
    with pgn.open("xb") as f:
        for i in range(count):
            ti = i % len(TEMPLATES)
            first, queenless, reply, movetext = TEMPLATES[ti]
            year = 1998 + ((i * 17 + i // 29) % 29)
            month = 1 + ((i // 29) % 12)
            day = 1 + ((i * 3 + i // 128) % 28)
            white = i % 128
            black = (white + 1 + (i // 128) % 127) % 128
            result = RESULTS[(i // len(TEMPLATES) + ti) % len(RESULTS)]
            is_player = white == 0 or black == 0
            is_position = first == "e4"  # exact after 1.e4, no other transposition in these templates
            flags = (is_player, year >= YEAR, is_position, queenless, is_player and is_position, is_position)
            for index, member in enumerate(flags):
                if member:
                    membership_counts[index] += 1
                    if index < len(memberships):
                        memberships[index].update(struct.pack("<Q", i))
            if is_position:
                explorer_counts[(reply, result)] += 1
            template_counts[str(ti)] += 1
            result_counts[result] += 1
            text = (
                f'[Event "SyntheticEvent{i % 24:02}"]\n[Site "SyntheticVenue{i % 12:02}"]\n'
                f'[Date "{year:04}.{month:02}.{day:02}"]\n[Round "{1 + (i // 128) % 15}"]\n'
                f'[White "Player{white:03}"]\n[Black "Player{black:03}"]\n[Result "{result}"]\n\n'
                f'{movetext} {result}\n\n'
            ).encode("ascii")
            f.write(text)
            source_hash.update(text)
    cases = {op: {"count": membership_counts[i],
                  "ordinal_membership_sha256": memberships[i].hexdigest() if i < len(memberships) else None}
             for i,op in enumerate(OPERATIONS)}
    receipt = {
        "schema": 1, "kind": "synthetic-authored-portable-seven-tag-roster",
        "description": "Repeated original synthetic standard-start mainlines; no annotations, variants, custom starts or unknown results. No claim of real game distribution.",
        "records": count, "source_bytes": pgn.stat().st_size, "source_sha256": source_hash.hexdigest(),
        "template_count": len(TEMPLATES), "template_occurrences": dict(template_counts),
        "results": dict(result_counts), "player": PLAYER, "since_year": YEAR,
        "position_fen": POSITION_FEN, "cases": cases,
        "explorer_expected_by_san_and_result": {f"{san}|{result}": n for (san,result),n in sorted(explorer_counts.items())},
        "ordinal_digest_definition": "SHA-256 of selected zero-based playable stream ordinals in ascending order, unsigned little-endian u64. Explorer uses move/ply words in app digest; independent fixture oracle states counts and SAN/result buckets only."
    }
    (out/"oracle.json").write_text(json.dumps(receipt,indent=2)+"\n",encoding="utf-8")
    print(json.dumps({k:receipt[k] for k in ("records","source_bytes","source_sha256","cases")},indent=2))

if __name__ == "__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("out",type=Path)
    parser.add_argument("--records",type=int,default=100000)
    args=parser.parse_args()
    if not 1 <= args.records <= 100000:
        parser.error("records must be 1..100000 (bounded synthetic fixture)")
    generate(args.out,args.records)
