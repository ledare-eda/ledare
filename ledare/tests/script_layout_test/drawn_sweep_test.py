# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A sweep of //ledare/tests/script_layout_test:drawn, a block drawn from
its procedural layout, at sizes that no target declares: the sweep draws
each variant from the script by the framework's steps in its process, as
its build's actions draw the block (ledare/layout/procedural/
script_drawer.py, `ScriptLayout`), through DRC, LVS and the spec after
layout, which measures each variant's cell. Its two variants take the two
branches of the script's choice by the sizes: four fingers a transistor,
whose two drain contacts it collects, and two, whose one it reaches.

Usage: drawn_sweep_test.py <the rlocation of drawn_sweep_arguments>
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format

from ledare.sweep import sweep, sweep_pb2

ARGUMENTS = ""


class DrawnSweepTest(unittest.TestCase):
    def test_sweep(self) -> None:
        directory = Path(tempfile.mkdtemp())
        plan = directory / "sizes.txtpb"
        plan.write_text(
            'pdk: "gf180mcuD"\n'
            'variants { name: "collected" parameters: "w { um: 4.4 } fingers: 4" }\n'
            "variants {\n"
            '  name: "reached"\n'
            '  parameters: "w { um: 1.76 } fingers: 2"\n'
            "}\n"
        )
        output = directory / "out"
        status = sweep.main(
            [f"@{ARGUMENTS}", str(plan), f"--out={output}", "--jobs=1", "--workers=1"]
        )
        report = text_format.Parse(
            (output / "report.txtpb").read_text(), sweep_pb2.SweepReport()
        )
        self.assertEqual(status, 0, report)
        collected, reached = report.variants
        for variant in (collected, reached):
            self.assertEqual(variant.error, "", variant.name)
            self.assertEqual(variant.drc.violations, 0, variant.name)
            self.assertTrue(
                variant.lvs.netlists_match and variant.lvs.properties_match,
                variant.name,
            )
            # The spec measured the variant's cell, before layout and after.
            for spec_report in (variant.schematic, variant.extracted):
                ((area,),) = [
                    [e for e in spec_report.expectations if e.label == "area"]
                ]
                self.assertTrue(area.passed, variant.name)
                self.assertAlmostEqual(
                    area.worst.value / (variant.width_um * variant.height_um * 1e-12),
                    1,
                )
        # The wider pair's script draws a larger cell.
        self.assertGreater(
            collected.width_um * collected.height_um,
            reached.width_um * reached.height_um,
        )


if __name__ == "__main__":
    ARGUMENTS = sys.argv.pop(1)
    unittest.main()
