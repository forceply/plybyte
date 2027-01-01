#!/usr/bin/env python3
"""Small deterministic safety tests, no chess benchmark or compilation."""
import importlib.util
import json
import pathlib
import sys
import tempfile
import types
import unittest

spec = importlib.util.spec_from_file_location("pilot", pathlib.Path(__file__).with_name("run-profile-pilot.py"))
pilot = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pilot)

class GuardTests(unittest.TestCase):
    def test_distinct_output_volume_and_all_limits(self):
        with tempfile.TemporaryDirectory() as td:
            root = pathlib.Path(td)
            scratch, output = root / "scratch", root / "output"
            scratch.mkdir(); output.mkdir()
            stdout, stderr = output / "out", output / "err"
            stdout.write_bytes(b"1234"); stderr.write_bytes(b"5678")
            free = {scratch: pilot.FLOOR, output: pilot.FLOOR}
            disk = lambda p: types.SimpleNamespace(free=free[p])
            check = lambda amount=0, limit=8: pilot.guard(
                scratch, output, stdout, stderr, log_limit=limit,
                disk_usage=disk, measure_tree=lambda _: amount)
            self.assertIsNone(check())
            free[output] -= 1
            self.assertIn("output free", check())
            free[output] += 1
            free[scratch] -= 1
            self.assertIn("scratch free", check())
            free[scratch] += 1
            self.assertIn("owned DB", check(pilot.BUDGET + 1))
            self.assertEqual(check(limit=7), "log limit")

    def test_successful_child_exit_cannot_admit_oversize_log(self):
        with tempfile.TemporaryDirectory() as td:
            root = pathlib.Path(td)
            scratch, output = root / "scratch", root / "output"
            scratch.mkdir(); output.mkdir()
            # A tiny child writes too much relative to the intentionally tiny
            # test cap, then exits successfully. Even if its exit precedes the
            # next poll, the final guard rejects admission.
            with self.assertRaisesRegex(RuntimeError, "log limit"):
                pilot.run(output, "oversize", [sys.executable, "-c", "print('x'*1024)"],
                          scratch, log_limit=8)
            receipt = json.loads((output / "oversize.perf.json").read_text())
            self.assertEqual(receipt["guard"], "log limit")

if __name__ == "__main__":
    unittest.main()
