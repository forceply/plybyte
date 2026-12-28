#!/usr/bin/env python3
"""Fail closed on every selected comparison cell; publish raw and summarized facts."""
import hashlib
import json
import pathlib
import re
import statistics
import sys

evidence, mode, work = pathlib.Path(sys.argv[1]), sys.argv[2], pathlib.Path(sys.argv[3])
n = int(sys.argv[4])
groups = {
    "native": ("cbh", "2cbh", "compact", "balanced", "extended"),
    "portable": ("pgn-stream", "pgn-resident", "pgn-disk", "scidvault", "compact", "balanced", "extended"),
}
expected = groups[mode]
reports = {a: json.loads((evidence / f"{a}.json").read_text(encoding="utf-8")) for a in expected}
query_arms = [a for a in expected if a != "pgn-stream"]
ref = reports[query_arms[0]]["measurements"]
out = {}
for a, report in reports.items():
    m = report["measurements"]
    assert m["game_count"] == n
    for k in ("plies", "mainline_sha256"):
        assert m[k] == ref[k], (a, k, m[k], ref[k])
    r = {k: v for k, v in report.items() if k not in ("measurements", "coverage")}
    r["game_count"], r["plies"], r["mainline_sha256"] = n, m["plies"], m["mainline_sha256"]
    if a in query_arms:
        r["query_median_ns"], r["query_p95_ns"] = {}, {}
        r["query_preparation_ns"], r["query_retained_bytes"] = {}, {}
        r["query_first_ns"] = {}
        assert set(m["queries"]) == set(ref["queries"])
        for k, cell in m["queries"].items():
            assert cell["output"] == ref["queries"][k]["output"], (a, k, cell["output"], ref["queries"][k]["output"])
            samples = cell["samples_ns"]
            assert len(samples) == 15 and all(isinstance(x, int) and x >= 0 for x in samples), (a, k)
            r["query_median_ns"][k] = statistics.median(samples)
            r["query_p95_ns"][k] = sorted(samples)[(len(samples) * 95 + 99) // 100 - 1]
            if "preparation_ns" in cell:
                assert isinstance(cell["first_after_preparation_ns"], int) and cell["first_after_preparation_ns"] >= 0
                r["query_first_ns"][k] = cell["first_after_preparation_ns"]
                r["query_preparation_ns"][k] = cell["preparation_ns"]
                r["query_retained_bytes"][k] = cell["retained_bytes"]
            else:
                assert isinstance(cell["first_after_catalogue_ns"], int) and cell["first_after_catalogue_ns"] >= 0
                r["query_first_ns"][k] = cell["first_after_catalogue_ns"]
        r["all_records_mainline_decode_ns"] = m["all_records_mainline_decode_ns"]
    else:
        r.update(m)
    for k in ("canonical_file_export", "stream_file_copy"):
        if k in r:
            assert r[k]["game_count"] == n and r[k]["mainline_sha256"] == ref["mainline_sha256"], (a, k)
    resource = (evidence / f"{a}.time.txt").read_text(encoding="utf-8")
    r["peak_process_rss_kib"] = int(re.search(r"Maximum resident set size \(kbytes\):\s+(\d+)", resource).group(1))
    out[a] = r

if mode == "portable":
    # Independent PGN standards reader; checks complete concatenated file, not
    # just the single-game PgnVault API. This is the projected orthodox corpus,
    # so UCI mainline words can be compared directly across all outputs.
    import chess
    import chess.pgn

    def oracle(path):
        h = hashlib.sha256()
        count = 0
        elo_ids = []
        elo_e4_ids = []
        e4 = chess.Board()
        e4.push_san("e4")
        e4_key = (e4.board_fen(),e4.turn,e4.castling_rights,e4.has_legal_en_passant())
        with path.open(encoding="utf-8") as f:
            while (game := chess.pgn.read_game(f)) is not None:
                assert not game.errors and game.board() == chess.Board(), path
                count += 1
                raw_elo = game.headers.get("WhiteElo", "")
                qualified_elo = raw_elo.isascii() and raw_elo.isdigit() and int(raw_elo) >= 2500
                if qualified_elo:
                    elo_ids.append(count)
                moves = list(game.mainline_moves())
                board = game.board()
                matched_e4 = False
                h.update(len(moves).to_bytes(8, "little"))
                for move in moves:
                    assert move != chess.Move.null(), path
                    h.update(move.uci().encode("ascii") + b"\0")
                    board.push(move)
                    matched_e4 |= (board.board_fen(),board.turn,board.castling_rights,board.has_legal_en_passant()) == e4_key
                if qualified_elo and matched_e4:
                    elo_e4_ids.append(count)
        return count, h.hexdigest(), [len(elo_ids), elo_ids[:25]], [len(elo_e4_ids), elo_e4_ids[:25]]

    want = oracle(work / "common.pgn")
    assert want[0] == n
    independent = json.loads((evidence / "oracle.json").read_text(encoding="utf-8"))
    for k in ("all", "root", "e4"):
        assert ref["queries"][k]["output"] == independent[k], (k, ref["queries"][k]["output"], independent[k])
    assert ref["queries"]["white_elo_2500"]["output"] == want[2]
    assert ref["queries"]["white_elo_2500_and_e4"]["output"] == want[3]
    for a in ("pgn-stream", "pgn-resident", "compact", "balanced", "extended"):
        got = oracle(work / a / "export.pgn")
        assert got == want, (a, got, want)
    (evidence / "independent-pgn-reparse.json").write_text(json.dumps({"games": n, "all_moves_uci_sha256": want[1], "white_elo_2500": want[2], "white_elo_2500_and_e4": want[3], "independent_query_oracle": True, "passed": True}, indent=2) + "\n", encoding="utf-8")

summary = {
    "qualified": True,
    "group": mode,
    "records": n,
    "equivalence": "All starting Board96 and mainline moves; exact counted first 25 stable ordinals and opening continuation counts. Not full annotation/metadata equivalence. Portable outputs independently PGN-reparsed.",
    "measurement_notes": "Each arm is a separate process. Peak RSS includes build/open/catalogue/decode; it is not steady-state RSS. First query follows identity catalogue; OS caches are not flushed. Import/build/open/decode and written-file sync timings are distinct. Build/open are single observations; query medians/p95 are 15 repeats after first query; prepared warm repeats can reuse memoized successful statistics. Compare preparation plus first query separately. Do not use cross-run raw timing ratios.",
    "arms": out,
}
(evidence / "summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
print(json.dumps(summary, indent=2))
