import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "src"))

from flamegrapher_sdk import Profile, encode, record  # noqa: E402

CLI = os.environ.get("FLAMEGRAPHER") or shutil.which("flamegrapher")


class SdkTest(unittest.TestCase):
    def build(self):
        p = Profile("py test", root_name="all steps")
        n = p.add_stack(["app", "src", "main.py"], 1_500_000_000)
        p.set_detail(n, "compile main.py")
        h = p.child(n, "os.py")
        p.add(h, 20_000_000)
        p.set_category(h, "header")
        p.add_stack(["app", "link"], 500_000_000)
        p.wall_ns = 1_800_000_000
        return p

    def test_header_and_magic(self):
        raw = encode(self.build(), compress=False)
        self.assertEqual(raw[:6], b"FLMG\x01\x00")

    def test_spans(self):
        p = Profile("spans")
        with p.span("outer"):
            with p.span("inner"):
                pass

        @p.span("fn")
        def f():
            return 3

        self.assertEqual(f(), 3)
        self.assertEqual(p._nodes[0].steps, 3)

    def test_record(self):
        def leaf():
            return sum(range(100))

        def top():
            return leaf()

        with record("rec") as prof:
            top()
        names = [prof._strings[n.name] for n in prof._nodes]
        self.assertTrue(any(s.startswith("SdkTest.test_record.<locals>.top") for s in names))

    @unittest.skipUnless(CLI, "flamegrapher binary not found (set FLAMEGRAPHER)")
    def test_viewer_reads_it(self):
        for compress in (False, True):
            with tempfile.TemporaryDirectory() as d:
                f = os.path.join(d, "t.flamegraph")
                self.build().write(f, compress=compress)
                j = os.path.join(d, "t.json")
                subprocess.run([CLI, "convert", f, "json", "-o", j], check=True, capture_output=True)
                with open(j, encoding="utf-8") as fh:
                    doc = json.load(fh)
                self.assertEqual(doc["title"], "py test")
                self.assertEqual(doc["root"]["time_ns"], 2_000_000_000)
                self.assertEqual(doc["root"]["children"][0]["children"][0]["children"][0]["children"][0]["category"], "header")


if __name__ == "__main__":
    unittest.main()
