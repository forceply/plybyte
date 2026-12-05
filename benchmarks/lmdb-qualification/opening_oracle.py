#!/usr/bin/env python3
"""Independent mainline opening oracle for the practical native benchmark.

Uses python-chess, not GigaChess or PlyByte's Key, replay or accumulator.
The input is the checksum-verified CBVault 0.4.0 PGN projection. Its text
metadata is a reference, not a proof of native-only result classifications.
"""
import argparse
import collections
import hashlib
import json
import pathlib
import chess
import chess.pgn

ROOT = pathlib.Path(__file__).resolve().parents[2]
FENS = [
    chess.STARTING_FEN,
    "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1",
    "rnbqkbnr/pp1ppppp/8/2p5/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2",
    "rnbqkbnr/pppppppp/8/8/3P4/8/PPP1PPPP/RNBQKBNR b KQkq - 0 1",
    "rnbqkb1r/pppppppp/5n2/8/8/5N2/PPPPPPPP/RNBQKB1R w KQkq - 2 2",
]
FILTERS = ["all", "player", "opponent-preparation", "filtered-draw"]
MODES = ["FirstPerGame", "All"]
RESULTS = {"1-0": "white_wins", "0-1": "black_wins", "1/2-1/2": "draws", "*": "unfinished"}
FIELDS = ["count", "white_wins", "black_wins", "draws", "unfinished", "unknown", "rating_sum", "rating_count"]

def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

def board_key(board):
    # Piece identity, active side, variant, actual castling rook squares and
    # legally capturable EP square. Do not include FEN clocks or history.
    return (
        board.pawns, board.knights, board.bishops, board.rooks, board.queens,
        board.kings, board.occupied_co[chess.WHITE], board.occupied_co[chess.BLACK],
        board.turn, board.chess960, board.clean_castling_rights(),
        board.ep_square if board.has_legal_en_passant() else None,
    )

def moves2(board, move):
    if move is None:
        return None
    if not move:
        return 0xffff
    # The shared wire format uses king-to-rook castling, including orthodox.
    canonical = chess.Move.from_uci(board.uci(move, chess960=True))
    promotion = {None: 0, chess.KNIGHT: 1, chess.BISHOP: 2, chess.ROOK: 3, chess.QUEEN: 4}
    return canonical.from_square | (canonical.to_square << 6) | (promotion[canonical.promotion] << 12)

def rating(value):
    try:
        n = int(value)
    except (ValueError, TypeError):
        return None
    return n if 1 <= n <= 65535 else None

def add(buckets, word, result, ratings):
    stats = buckets.setdefault(word, dict.fromkeys(FIELDS, 0))
    stats["count"] += 1
    stats[result] += 1
    for n in ratings:
        if n is not None:
            stats["rating_sum"] += n
            stats["rating_count"] += 1

def compute(path, expected_count=None):
    targets = {board_key(chess.Board(fen)): i for i, fen in enumerate(FENS)}
    buckets = {(f, p, m): {} for f in FILTERS for p in range(len(FENS)) for m in MODES}
    population = collections.Counter()
    first_player = None
    games = plies = 0
    with path.open(encoding="utf-8") as stream:
        while (game := chess.pgn.read_game(stream)) is not None:
            games += 1
            board = game.board()
            if game.errors or not board.is_valid():
                raise ValueError(f"invalid PGN game {games}")
            headers = game.headers
            names = [headers.get("White", "").lower(), headers.get("Black", "").lower()]
            if games == 1:
                first_player = headers.get("White", "")
            result = RESULTS.get(headers.get("Result"), "unknown")
            population[result] += 1
            ratings = [rating(headers.get("WhiteElo")), rating(headers.get("BlackElo"))]
            filters = ["all"]
            if first_player.lower() in names:
                filters.append("player")
                if all(n is not None and 1800 <= n <= 3000 for n in ratings):
                    filters.append("opponent-preparation")
            if result == "draws" and any(n.startswith("a") for n in names):
                filters.append("filtered-draw")
            seen = set()
            node = game
            while True:
                next_node = node.next()
                move = next_node.move if next_node is not None else None
                target = targets.get(board_key(board))
                if target is not None:
                    word = moves2(board, move)
                    for f in filters:
                        add(buckets[f, target, "All"], word, result, ratings)
                        if target not in seen:
                            add(buckets[f, target, "FirstPerGame"], word, result, ratings)
                    seen.add(target)
                if move is None:
                    break
                if not move:
                    if board.is_check():
                        raise ValueError(f"illegal null move in game {games}")
                elif not board.is_legal(move):
                    raise ValueError(f"illegal PGN move in game {games}")
                board.push(move)
                plies += 1
                node = next_node
    if games == 0 or (expected_count is not None and games != expected_count):
        raise ValueError(f"unexpected game count {games}")
    rows = []
    for f in FILTERS:
        for p in range(len(FENS)):
            for m in MODES:
                stats = buckets[f, p, m]
                rows.append({"filter": f, "position": p, "occurrences": m,
                             "stats": [[k, stats[k]] for k in sorted(stats, key=lambda k: -1 if k is None else k)]})
    return {"games": games, "mainline_plies": plies, "first_player": first_player,
            "result_population": dict(population), "openings": rows}

def compare(reference, native):
    # Preserve each full bucket mismatch. Do not silently equate PGN '*' with
    # native Unknown or reconcile player-name differences.
    assert reference["games"] == native["games"]
    expected = {(r["filter"], r["position"], r["occurrences"]): r["stats"] for r in reference["openings"]}
    seen = set()
    mismatches = []
    for r in native["openings"]:
        key = (r["filter"], r["position"], r["occurrences"])
        assert key not in seen and key in expected
        seen.add(key)
        if r["stats"] != expected[key]:
            mismatches.append({"key": key, "pgn": expected[key], "native": r["stats"]})
    return {"compared": len(seen), "complete_registry": len(seen) == len(expected),
            "matched": len(seen)-len(mismatches), "mismatches": mismatches}

def main():
    p = argparse.ArgumentParser()
    p.add_argument("--pgn", type=pathlib.Path, required=True)
    p.add_argument("--out", type=pathlib.Path, required=True)
    p.add_argument("--tier", choices=["smoke"], default="smoke")
    p.add_argument("--native-report", type=pathlib.Path, action="append", default=[])
    a = p.parse_args()
    manifest = json.loads((ROOT/"benchmarks/upstream/native-manifest.json").read_text())["tiers"][a.tier]
    assert chess.__version__ == "1.11.2"
    assert sha(a.pgn) == manifest["export_sha256"]["2cbh"]
    d = compute(a.pgn, manifest["games"])
    assert d["mainline_plies"] == manifest["mainline_plies"]
    d.update({"python_chess": chess.__version__, "source_archive_sha256": manifest["sha256"],
              "pgn_sha256": sha(a.pgn), "method": "independent full PGN mainline replay; no native matcher or accumulator",
              "limitations": "PGN projection may not preserve native-only score distinctions or exact name spelling; mismatches are reported, not normalized"})
    d["comparisons"] = [{"file": str(f), **compare(d, json.loads(f.read_text()))} for f in a.native_report]
    a.out.write_text(json.dumps(d, indent=2)+"\n")
    print("independent reference", d["games"], d["mainline_plies"], len(d["openings"]))
    if any(r["mismatches"] or not r["complete_registry"] for r in d["comparisons"]):
        raise SystemExit(1)

if __name__ == "__main__":
    main()
