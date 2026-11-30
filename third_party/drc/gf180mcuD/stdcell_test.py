# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Reviewed standard-cell findings, pending those GDS files in the pin."""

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
ROOTS = [Path(value) for value in sys.argv[1:] if value.startswith("/")]
sys.argv[1:] = []


class StandardCellTest(unittest.TestCase):
    def test_standard_cells(self) -> None:
        """Pin every reviewed top, marker and reason once GDS is present."""
        resources = Resources.for_pdk("gf180mcuD")
        roots = ROOTS or [
            resources.pdk_root / f"gf180mcuD/libs.ref/{name}/gds"
            for name in ("gf180mcu_fd_sc_mcu7t5v0", "gf180mcu_fd_sc_mcu9t5v0")
        ]
        files = {file.name: file for root in roots for file in root.rglob("*.gds")}
        self.assertTrue(files, "waiting for standard-cell GDS in the pin")
        expectation_path = (
            Path(EXPECTATIONS)
            if Path(EXPECTATIONS).is_absolute()
            else locate(EXPECTATIONS)
        )
        expected = library_findings_pb2.LibraryFindings.FromString(
            expectation_path.read_bytes()
        )
        self.assertEqual(set(files), {cell.file for cell in expected.cells})
        decks = [
            deck
            for deck in configuration("gf180mcuD").decks
            if deck.id in ("own", "guidelines")
        ]
        with tempfile.TemporaryDirectory() as temporary:
            for cell in expected.cells:
                path = files[cell.file]
                self.assertEqual(
                    hashlib.sha256(path.read_bytes()).hexdigest(), cell.gds_sha256
                )
                layout = kdb.Layout()
                layout.read(str(path))
                self.assertEqual(
                    [top.name for top in layout.top_cells()], [cell.top_cell]
                )
                actual: dict[tuple[str, str], list[str]] = {}
                for deck in decks:
                    rules = runner._klayout(
                        resources,
                        deck.klayout_drc,
                        path,
                        cell.top_cell,
                        Path(temporary) / path.stem / deck.id,
                    )
                    actual.update(
                        {
                            (deck.id, rule.name): sorted(
                                place.value
                                for violation in rule.violations
                                for place in violation.places
                            )
                            for rule in rules
                            if rule.violations
                        }
                    )
                self.assertEqual(
                    actual,
                    {
                        (finding.deck or "own", finding.rule): sorted(finding.markers)
                        for finding in cell.findings
                    },
                    cell.file,
                )
                self.assertTrue(all(finding.explanation for finding in cell.findings))


if __name__ == "__main__":
    if not sys.flags.isolated:
        # The GDS is external data. Keep only Bazel's import paths.
        code = (
            f"import sys, runpy; sys.path[:] = {sys.path!r}; "
            f"runpy.run_path({__file__!r}, run_name='__main__')"
        )
        raise SystemExit(
            subprocess.call(
                [sys.executable, "-I", "-c", code, EXPECTATIONS, *map(str, ROOTS)]
            )
        )
    unittest.main()
