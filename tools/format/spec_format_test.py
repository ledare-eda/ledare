# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Exercise the formatter of benches, specs and looks as data in a disposable
repo: it formats .bench, .spec and .look files, leaves one that doesn't read
as it is, failing either mode, and Ruff's formatter leaves them alone. The discovery
that it shares with the textproto formatter is textproto_format_test's."""

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

_BENCH = """x=fixture(ground=net('vss'),labels=[label(net('vss'),at=port('DUT.vss'))],elements={"DUT":dut(at=(10,10))})
bench(measurements={"m":operating_point(x,currents=[source('VDD')])})
"""

_BENCH_FORMATTED = """x = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (10, 10)),
    },
    labels = [
        label(net("vss"), at = port("DUT.vss")),
    ],
)

bench(
    measurements = {
        "m": operating_point(x, currents = [source("VDD")]),
    },
)
"""

_SPEC = """spec(no_activity='x',tests={"t":test(expect=[at_most((1),q("1 V")+q('2 V'),label='l')])})
"""

_SPEC_FORMATTED = """spec(
    no_activity = "x",
    tests = {
        "t": test(
            expect = [at_most(1, q("1 V") + q("2 V"), label = "l")],
        ),
    },
)
"""


_LOOK = """look(queries={"t":query(test='t',where=corners( 'ss' ),columns=[v( net("out") )])})
"""

_LOOK_FORMATTED = """look(
    queries = {
        "t": query(
            test = "t",
            where = corners("ss"),
            columns = [v(net("out"))],
        ),
    },
)
"""


class SpecFormatTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        self.env = {
            key: value
            for key, value in os.environ.items()
            if not key.startswith("GIT_")
        }
        self.env["BUILD_WORKSPACE_DIRECTORY"] = str(self.root)
        self.env["BUILD_WORKING_DIRECTORY"] = str(self.root)
        files = runfiles.Create()
        assert files is not None
        formatter = files.Rlocation(os.environ["SPEC_FORMAT_RUNFILE"])
        ruff = files.Rlocation(os.environ["RUFF_FORMAT_RUNFILE"])
        assert formatter is not None and ruff is not None
        self.formatter = formatter
        self.ruff = ruff
        subprocess.run(
            ["git", "init", "--quiet"],
            cwd=self.root,
            env=self.env,
            check=True,
            capture_output=True,
        )

    def _run(self, mode: str, *paths: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [self.formatter, mode, *paths],
            cwd=self.root,
            env=self.env,
            check=False,
            capture_output=True,
            text=True,
        )

    def test_check_and_fix(self) -> None:
        bench = self.root / "block.bench"
        spec = self.root / "block.spec"
        look = self.root / "block.look"
        bench.write_text(_BENCH)
        spec.write_text(_SPEC)
        look.write_text(_LOOK)
        (self.root / "other.txtpb").write_text(_SPEC)
        result = self._run("check")
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("block.bench (formatted)", result.stdout)
        self.assertIn("block.spec (formatted)", result.stdout)
        self.assertIn("block.look (formatted)", result.stdout)
        self.assertEqual(bench.read_text(), _BENCH)
        self.assertEqual(spec.read_text(), _SPEC)
        self.assertEqual(look.read_text(), _LOOK)

        result = self._run("fix")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(bench.read_text(), _BENCH_FORMATTED)
        self.assertEqual(spec.read_text(), _SPEC_FORMATTED)
        self.assertEqual(look.read_text(), _LOOK_FORMATTED)
        self.assertEqual((self.root / "other.txtpb").read_text(), _SPEC)
        self.assertEqual(self._run("check").returncode, 0)

    def test_a_text_that_does_not_read(self) -> None:
        file = self.root / "broken.spec"
        source = "spec(tests = {})  # a note\n"
        file.write_text(source)
        for mode in ["check", "fix"]:
            result = self._run(mode, str(file))
            self.assertEqual(result.returncode, 1)
            self.assertIn("broken.spec:1:19: a comment", result.stderr)
            self.assertEqual(file.read_text(), source)

    def test_ruff_leaves_benches_and_specs_alone(self) -> None:
        # rules_lint gives Ruff every *.spec, as linguist reads it as
        # Python's; the format's own formatter formats it.
        spec = self.root / "block.spec"
        spec.write_text(_SPEC)
        for mode in ["check", "fix"]:
            result = subprocess.run(
                [self.ruff, mode, str(spec)],
                cwd=self.root,
                env=self.env,
                check=False,
                capture_output=True,
                text=True,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(spec.read_text(), _SPEC)


if __name__ == "__main__":
    unittest.main()
