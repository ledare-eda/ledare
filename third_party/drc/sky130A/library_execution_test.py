# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Keep real-library equivalence with the ordinary production KLayout runner."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from third_party.drc import isolated_klayout, runner
from third_party.drc.resources import Resources, configuration, locate
from third_party.drc.sky130A import library_checks


class LibraryExecutionTest(unittest.TestCase):
    def test_original_tops_and_both_complete_decks_match_ordinary_executions(
        self,
    ) -> None:
        resources = Resources.for_pdk("sky130A")
        decks = [
            deck
            for deck in configuration("sky130A").decks
            if deck.id in ("own", "guidelines")
        ]
        self.assertEqual([deck.id for deck in decks], ["own", "guidelines"])
        inputs = [
            (
                resources.pdk_root
                / "sky130A/libs.ref/sky130_fd_pr/gds/sky130_fd_pr.gds",
                [library_checks.PR_NPN],
            ),
            (
                locate(
                    "+source_archive+sky130_hd_cells/sky130A/libs.ref/sky130_fd_sc_hd/gds/sky130_fd_sc_hd.gds"
                ),
                ["sky130_fd_sc_hd__inv_1", "sky130_fd_sc_hd__dfrtp_1"],
            ),
        ]
        with tempfile.TemporaryDirectory() as temporary:
            for index, (gds, cells) in enumerate(inputs):
                with self.subTest(gds=gds.name):
                    directory = Path(temporary) / str(index)
                    library = isolated_klayout.LibraryInput(gds)
                    jobs = [
                        isolated_klayout.Job(
                            gds, cell, deck.klayout_drc, directory / cell / deck.id
                        )
                        for cell in cells
                        for deck in decks
                    ]
                    expected = [
                        runner._klayout(
                            resources,
                            job.deck,
                            gds,
                            job.cell,
                            job.work / "ordinary",
                            dbu_um=library.dbu_um,
                        )
                        for job in jobs
                    ]
                    actual = isolated_klayout.run(
                        resources, jobs, directory / "batch", library=library
                    )
                    # Full protobufs: passing declarations/descriptions as well
                    # as native marker types, cells, geometry and parsed bounds.
                    self.assertEqual(actual, expected)
                    if index == 0:
                        library_checks.check_primitive_rules(cells[0], actual[0])


if __name__ == "__main__":
    unittest.main()
