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
GDS_OVERRIDE = next(
    (arg.removeprefix("--gds=") for arg in sys.argv[1:] if arg.startswith("--gds=")),
    "",
)
if GDS_OVERRIDE:
    sys.argv.remove(f"--gds={GDS_OVERRIDE}")


class LibraryTest(unittest.TestCase):
    def test_library(self) -> None:
        """Pin every reported place: new errors and vanished findings both fail."""
        resources = Resources.for_pdk("sky130A")
        path = (
            locate(GDS_OVERRIDE)
            if GDS_OVERRIDE
            else resources.pdk_root / f"sky130A/libs.ref/{LIBRARY}/gds/{LIBRARY}.gds"
        )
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
        decks = [
            deck
            for deck in configuration("sky130A").decks
            if deck.id in ("own", "guidelines")
        ]
        actual: dict[tuple[str, str, str], list[str]] = {}
        with tempfile.TemporaryDirectory() as directory:
            # A library has multiple tops; check each without fabricating
            # interactions between unrelated cells in an aggregate layout.
            for cell in tops:
                for deck in decks:
                    rules = runner._klayout(
                        resources,
                        deck.klayout_drc,
                        path,
                        cell,
                        Path(directory) / deck.id / cell,
                    )
                    for rule in rules:
                        if rule.violations:
                            actual[deck.id, cell, rule.name] = sorted(
                                place.value
                                for error in rule.violations
                                for place in error.places
                            )
        pinned = {
            (f.deck or "own", f.cell, f.rule): sorted(f.markers)
            for f in expected.findings
        }
        added = {key: value for key, value in actual.items() if key not in pinned}
        self.assertFalse(added, f"new library findings: {added}")
        vanished = {key: value for key, value in pinned.items() if key not in actual}
        self.assertFalse(vanished, f"vanished library findings: {vanished}")
        changed = {
            key: (pinned[key], actual[key])
            for key in actual.keys() & pinned.keys()
            if actual[key] != pinned[key]
        }
        self.assertFalse(changed, f"changed library markers: {changed}")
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
                [
                    sys.executable,
                    "-I",
                    "-c",
                    code,
                    LIBRARY,
                    EXPECTATIONS,
                    *([f"--gds={GDS_OVERRIDE}"] if GDS_OVERRIDE else []),
                    *sys.argv[1:],
                ]
            )
        )
    unittest.main()
