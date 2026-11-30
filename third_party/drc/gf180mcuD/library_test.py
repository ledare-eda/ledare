# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Run the own deck on every pinned device-cell physical top."""

from __future__ import annotations

import hashlib
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import klayout.db as kdb

from third_party.drc import runner
from third_party.drc.gf180mcuD import library_findings_pb2
from third_party.drc.resources import Resources, configuration, locate

EXPECTATIONS = sys.argv.pop(1)


class LibraryTest(unittest.TestCase):
    def test_pinned_devices(self) -> None:
        """Pin the GDS inventory, hashes, tops and every reported place."""
        resources = Resources.for_pdk("gf180mcuD")
        directory = resources.pdk_root / "gf180mcuD/libs.ref/gf180mcu_fd_pr/gds"
        expected = library_findings_pb2.LibraryFindings.FromString(
            locate(EXPECTATIONS).read_bytes()
        )
        self.assertEqual(
            {path.name for path in directory.glob("*.gds")},
            {cell.file for cell in expected.cells},
        )
        deck = next(d for d in configuration("gf180mcuD").decks if d.id == "own")
        with tempfile.TemporaryDirectory() as temporary:
            for cell in expected.cells:
                path = directory / cell.file
                self.assertEqual(
                    hashlib.sha256(path.read_bytes()).hexdigest(), cell.gds_sha256
                )
                layout = kdb.Layout()
                layout.read(str(path))
                self.assertEqual(
                    [top.name for top in layout.top_cells()], [cell.top_cell]
                )
                rules = runner._klayout(
                    resources,
                    deck.klayout_drc,
                    path,
                    cell.top_cell,
                    Path(temporary) / path.stem,
                )
                actual = {
                    rule.name: sorted(
                        place.value
                        for violation in rule.violations
                        for place in violation.places
                    )
                    for rule in rules
                    if rule.violations
                }
                self.assertEqual(
                    actual,
                    {
                        finding.rule: sorted(finding.markers)
                        for finding in cell.findings
                    },
                    cell.file,
                )
                self.assertTrue(all(f.explanation for f in cell.findings))


if __name__ == "__main__":
    if not sys.flags.isolated:
        # The pinned GDS is external data. Keep only Bazel's import paths.
        code = (
            f"import sys, runpy; sys.path[:] = {sys.path!r}; "
            f"runpy.run_path({__file__!r}, run_name='__main__')"
        )
        raise SystemExit(
            subprocess.call([sys.executable, "-I", "-c", code, EXPECTATIONS])
        )
    unittest.main()
