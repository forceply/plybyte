import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[2]
RUNNER = ROOT / "scripts" / "paired-bench.py"

class PairedRunnerTests(unittest.TestCase):
    def run_pair(self, base, head):
        with tempfile.TemporaryDirectory() as tmp:
            p = pathlib.Path(tmp)
            a, b = p / "a.py", p / "b.py"
            a.write_text("print(" + repr(json.dumps(base)) + ")")
            b.write_text("print(" + repr(json.dumps(head)) + ")")
            out = p / "results.json"
            proc = subprocess.run([sys.executable,str(RUNNER),"--baseline",sys.executable,
                "--candidate",sys.executable,"--baseline-arg",str(a),"--candidate-arg",str(b),
                "--workload","harness-self-check","--corpus-sha256","0"*64,"--output",str(out)],
                cwd=ROOT,capture_output=True,text=True)
            return proc.returncode,json.loads(out.read_text()),json.loads(out.with_suffix(".summary.json").read_text())
    def test_equal(self):
        base={"samples_ns":[100]*100,"result":{"ids":[1,2]}}
        head={"samples_ns":[50]*100,"result":{"ids":[1,2]}}
        code,rows,summary=self.run_pair(base,head)
        self.assertEqual(code,0)
        self.assertEqual(len(rows),10)
        self.assertTrue(summary["comparable"])
        self.assertEqual(summary["ratios"]["median_ns"]["median"],2)
    def test_mismatch_retained(self):
        base={"samples_ns":[100]*30,"result":[1,2]}
        head={"samples_ns":[50]*30,"result":[2,1]}
        code,rows,summary=self.run_pair(base,head)
        self.assertNotEqual(code,0)
        self.assertTrue(summary["semantic_mismatch"])
        self.assertTrue(all(r["status"]=="failed" for r in rows))
        self.assertEqual(summary["ratios"],{})
    def test_unsupported_not_scored(self):
        base={"samples_ns":[100]*30,"result":[1]}
        code,rows,summary=self.run_pair(base,{"status":"unsupported","reason":"not implemented"})
        self.assertEqual(code,0)
        self.assertFalse(summary["comparable"])
        self.assertEqual(summary["status_counts"]["unsupported"],5)
        self.assertEqual(summary["ratios"],{})
if __name__=="__main__":
    unittest.main()
