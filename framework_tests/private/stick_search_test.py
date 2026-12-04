# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The search runner's own function, without a search (stick_search.py): the
diagram that it searches where `--diagram` leaves it out, the block's
checked-in one, `blocks/<block>/<block>.stk` for a block that draws from its
own diagram, else its example, `framework_tests/private/stick/<block>.stk`; and that
in the runfiles, which hold the source tree's diagrams as the BUILD file's
`_STICK_FILES` names them, it is that file for each block that the runner
takes; and the files of each variant that it hands the search, in the
package that declares the variant, the low-offset OTA's in the OTA's. The
test's arguments give the files, `--diagram=block:rlocationpath` each."""

from __future__ import annotations

import argparse
import os
import sys
import unittest
from pathlib import Path

from framework_tests.private import stick_draw_report, stick_search

# The test's arguments: each diagram's file, by its block, as the BUILD file
# names it, by its path in the runfiles.
GIVEN: dict[str, str] = {}


class DefaultDiagramTest(unittest.TestCase):
    def _workspace(self, *files: str) -> Path:
        workspace = Path(os.environ["TEST_TMPDIR"]) / self.id()
        for file in files:
            path = workspace / file
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("")
        return workspace

    def test_an_example_where_the_block_has_no_diagram(self) -> None:
        workspace = self._workspace("framework_tests/private/stick/b.stk")
        self.assertEqual(
            stick_search.default_diagram(workspace, "b"),
            workspace / "framework_tests/private/stick/b.stk",
        )

    def test_the_blocks_own_diagram_where_it_has_one(self) -> None:
        workspace = self._workspace("blocks/b/b.stk")
        self.assertEqual(
            stick_search.default_diagram(workspace, "b"),
            workspace / "blocks/b/b.stk",
        )

    def test_the_blocks_own_over_an_example(self) -> None:
        workspace = self._workspace(
            "blocks/b/b.stk", "framework_tests/private/stick/b.stk"
        )
        self.assertEqual(
            stick_search.default_diagram(workspace, "b"),
            workspace / "blocks/b/b.stk",
        )

    def test_each_blocks_checked_in_diagram(self) -> None:
        # The runfiles' repository stands for the source tree, holding
        # every diagram's file and nothing else of either place.
        self.assertEqual(sorted(GIVEN), sorted(stick_draw_report.PDKS))
        for block, path in GIVEN.items():
            with self.subTest(block=block):
                repository, relative = path.split("/", 1)
                workspace = Path(os.environ["TEST_SRCDIR"]) / repository
                found = stick_search.default_diagram(workspace, block)
                self.assertEqual(found, workspace / relative)
                self.assertTrue(found.exists(), found)


class VariantInputsTest(unittest.TestCase):
    def test_a_variant_of_another_package_reads_its_packages_files(self) -> None:
        self.assertEqual(
            stick_search.variant_inputs("ota_low_offset", "ota_low_offset", "sky130A"),
            [
                "blocks/ota/ota_low_offset_sky130A_parameters.binpb",
                "blocks/ota/ota_low_offset_sky130A_schematic_circuit.binpb",
                "blocks/ota/ota_low_offset_sky130A_net_images.binpb",
                "pdks/sky130A/sky130A.binpb",
            ],
        )

    def test_a_blocks_own_variant_reads_its_blocks_files(self) -> None:
        self.assertEqual(
            stick_search.variant_inputs("strongarm", "strongarm", "gf180mcuD")[0],
            "blocks/strongarm/strongarm_gf180mcuD_parameters.binpb",
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--diagram", action="append", default=[])
    args, rest = parser.parse_known_args()
    for given in args.diagram:
        block, path = given.split(":")
        GIVEN[block] = path
    unittest.main(argv=[sys.argv[0], *rest])
