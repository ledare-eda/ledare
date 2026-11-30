# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The search for a better track order end to end (stick_search.py, and
//ledare/layout/stick/search's `stick_search`), on the voltage divider,
whose four declared variants, two on each PDK, draw quickest: its diagram
has no tracks, so the search draws it strictly in every variant, frees
nothing, finds no candidate and proposes nothing; for gf180mcuD, its two
variants there count, which the table says; and `--apply`, on a copy of the diagram, has
nothing to write, so the copy keeps its text. And a run that the search
refuses writes nothing, its text report from an earlier run's neither,
through a link to the diagram or otherwise. It runs the runner as the
designer does, its draws one at a time."""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.layout.stick.search import search_report_pb2

ARGS = argparse.Namespace()


def _located(path: str) -> str:
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(path)
    assert found is not None, path
    return found


class SearchTest(unittest.TestCase):
    def test_a_diagram_without_tracks_keeps_its_text(self) -> None:
        work = Path(os.environ["TEST_TMPDIR"])
        diagram = work / "voltage_divider.stk"
        text = Path(_located(ARGS.diagram)).read_text()
        diagram.write_text(text)
        output = work / "search"
        ran = subprocess.run(
            [
                _located(ARGS.search),
                "--block=voltage_divider",
                f"--diagram={diagram}",
                f"--output={output}",
                "--for=gf180mcuD",
                "--apply",
                "--jobs=1",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
        self.assertEqual(diagram.read_text(), text)
        # Its outputs and nothing else: no proposal, so no text or diff.
        self.assertEqual(
            sorted(p.name for p in output.iterdir()),
            ["report.binpb", "report.txtpb", "table.md"],
        )
        report = text_format.Parse(
            (output / "report.txtpb").read_text(), search_report_pb2.SearchReport()
        )
        self.assertEqual(report.block, "voltage_divider")
        self.assertEqual(report.counted_pdk, "gf180mcuD")
        self.assertIn("not an optimum across the variants", report.heuristic)
        self.assertEqual(len(report.strict), 4)
        self.assertTrue(all(r.passed for r in report.strict), report.strict)
        self.assertEqual(list(report.freed), [])
        self.assertEqual(list(report.candidates), [])
        self.assertFalse(report.HasField("proposal"))
        table = (output / "table.md").read_text()
        self.assertIn("| voltage_divider on gf180mcuD | yes |", table)
        self.assertIn("| voltage_divider on sky130A | no |", table)
        self.assertIn("No proposal", table)
        self.assertIn("`--apply` has nothing to write.", table)

    def test_a_refused_run_writes_nothing_through_a_link(self) -> None:
        # An earlier run's binary report, and a text report that links to
        # the diagram: a run that the search refuses before it writes, as
        # for limits that the lowering wouldn't take, renders no text report
        # from the stale one, so neither the link nor the diagram changes.
        work = Path(os.environ["TEST_TMPDIR"]) / "refused"
        work.mkdir()
        diagram = work / "voltage_divider.stk"
        text = Path(_located(ARGS.diagram)).read_text()
        diagram.write_text(text)
        output = work / "search"
        output.mkdir()
        stale = search_report_pb2.SearchReport(block="an earlier run's")
        (output / "report.binpb").write_bytes(stale.SerializeToString())
        (output / "report.txtpb").symlink_to(diagram)
        ran = subprocess.run(
            [
                _located(ARGS.search),
                "--block=voltage_divider",
                f"--diagram={diagram}",
                f"--output={output}",
                "--limits=0,1,1",
                "--jobs=1",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(ran.returncode, 2, ran.stdout + ran.stderr)
        self.assertIn("--limits=0,1,1", ran.stderr)
        self.assertEqual(diagram.read_text(), text)
        self.assertTrue((output / "report.txtpb").is_symlink())
        self.assertEqual((output / "report.txtpb").readlink(), diagram)
        self.assertEqual(
            (output / "report.binpb").read_bytes(), stale.SerializeToString()
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--search", required=True)
    parser.add_argument("--diagram", required=True)
    ARGS, rest = parser.parse_known_args()
    unittest.main(argv=[sys.argv[0], *rest])
