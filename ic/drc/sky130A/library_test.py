"""Run the own deck on every top cell in the pinned physical libraries."""

from __future__ import annotations

import hashlib
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import klayout.db as kdb
from google.protobuf import text_format

from ic.drc import runner
from ic.drc.resources import Resources, configuration, locate
from ic.drc.sky130A import library_findings_pb2

LIBRARY = sys.argv.pop(1)
EXPECTATIONS = sys.argv.pop(1)


class LibraryTest(unittest.TestCase):
    def test_library(self) -> None:
        """Pin every reported place: new errors and vanished findings both fail."""
        resources = Resources.for_pdk("sky130A")
        path = resources.pdk_root / f"sky130A/libs.ref/{LIBRARY}/gds/{LIBRARY}.gds"
        self.assertTrue(path.is_file(), f"pin the {LIBRARY} ciel archive first")
        expected = text_format.Parse(
            locate(EXPECTATIONS).read_text(), library_findings_pb2.LibraryFindings()
        )
        self.assertEqual(
            hashlib.sha256(path.read_bytes()).hexdigest(), expected.gds_sha256
        )
        layout = kdb.Layout()
        layout.read(str(path))
        tops = sorted(cell.name for cell in layout.top_cells())
        self.assertEqual(len(tops), expected.top_cells)
        deck = next(d for d in configuration("sky130A").decks if d.id == "own")
        actual: dict[tuple[str, str], list[str]] = {}
        with tempfile.TemporaryDirectory() as directory:
            # A library has multiple tops; check each without fabricating
            # interactions between unrelated cells in an aggregate layout.
            for cell in tops:
                rules = runner._klayout(
                    resources, deck.klayout_drc, path, cell, Path(directory) / cell
                )
                for rule in rules:
                    if rule.violations:
                        actual[cell, rule.name] = sorted(
                            place.value
                            for error in rule.violations
                            for place in error.places
                        )
        self.assertEqual(
            actual, {(f.cell, f.rule): sorted(f.markers) for f in expected.findings}
        )
        self.assertTrue(all(f.explanation for f in expected.findings))


if __name__ == "__main__":
    if not sys.flags.isolated:
        # Read physical-library data in isolated Python, including when
        # launched by Bazel. Keep only the launcher's declared import paths.
        code = (
            f"import sys, runpy; sys.path[:] = {sys.path!r}; "
            f"runpy.run_path({__file__!r}, run_name='__main__')"
        )
        raise SystemExit(
            subprocess.call(
                [sys.executable, "-I", "-c", code, LIBRARY, EXPECTATIONS, *sys.argv[1:]]
            )
        )
    unittest.main()
