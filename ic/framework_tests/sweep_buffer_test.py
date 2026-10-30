"""The buffer's sweep, as `bazel run //ic/blocks/buffer:buffer_sweep` runs
it, from the file of arguments that the buffer's target writes: a variant
that widens the second stage past `inverter_x3` places a cell that no
target declares, which the sweep reports, as the buffer's children test
would name it, and checks all the same; one whose first stage is at
`inverter_x3`'s parameters, its widths and its well tap between the rows on
sky130A, places a declared child's cell, and reports none."""

from __future__ import annotations

import contextlib
import io
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format

from ic.ledare.sweep import sweep, sweep_pb2

# The buffer's sweep's arguments, in the runfiles of `:buffer_sweep`,
# which BUILD gives the test (`<name>_sweep_arguments`, ic/ledare/ledare.bzl).
_ARGUMENTS = "_main/ic/blocks/buffer/buffer_sweep_arguments.args"

# The schematics only, and the one test that simulates nothing, the area
# of the layout that the layout generator draws.
_SWEEP = """
pdk: "sky130A"
tests: "test_area"
schematic_only: true
variants { name: "base" }
variants { name: "second_wide" parameters: "second { wn { um: 3.0 } wp { um: 7.5 } }" }
variants {
  name: "first_x3"
  parameters: "first { wn { um: 2.52 } wp { um: 6.3 } well_tap_between_rows: true }"
}
"""


class SweepBufferTest(unittest.TestCase):
    def test_a_wider_second_stage_is_undeclared(self) -> None:
        directory = Path(tempfile.mkdtemp())
        plan = directory / "sweep.textproto"
        plan.write_text(_SWEEP)
        output = directory / "out"
        printed = io.StringIO()
        with contextlib.redirect_stdout(printed):
            status = sweep.main(
                [
                    f"@{_ARGUMENTS}",
                    str(plan),
                    f"--out={output}",
                    "--jobs=1",
                    "--workers=1",
                ]
            )
        # An undeclared instance isn't the sweep's failure.
        self.assertEqual(status, 0, printed.getvalue())
        report = text_format.Parse(
            (output / "report.textproto").read_text(), sweep_pb2.SweepReport()
        )
        base, wide, first = report.variants
        self.assertEqual(
            list(wide.undeclared),
            [
                sweep_pb2.UndeclaredInstance(
                    instance="X2",
                    generator="ic.blocks.inverter.inverter:inverter",
                    child="second",
                    target="//ic/blocks/buffer:inverter_x3",
                    differences=["wn.um: 3.0, not 2.52", "wp.um: 7.5, not 6.3"],
                )
            ],
        )
        # The buffer's own stages, and a first stage at inverter_x3's
        # parameters, the second child's, are declared targets.
        self.assertEqual(list(base.undeclared), [])
        self.assertEqual(list(first.undeclared), [])
        for variant in report.variants:
            # Its benches were built, and it was checked: its area, which
            # the spec measures on the layout that the variant's parameters
            # draw.
            self.assertEqual(variant.undeclared_error, "")
            self.assertEqual(variant.error, "")
            self.assertEqual(
                [e.label for e in variant.schematic.expectations], ["area"]
            )
        self.assertGreater(
            wide.schematic.expectations[0].worst.value,
            base.schematic.expectations[0].worst.value,
        )
        out = printed.getvalue()
        header = next(line for line in out.splitlines() if line.startswith("variant"))
        self.assertIn("undeclared", header.split())
        self.assertIn(
            "  second_wide: X2: made by ic.blocks.inverter.inverter:inverter at "
            "parameters that are no child's: they differ from second "
            "(//ic/blocks/buffer:inverter_x3)'s in wn.um: 3.0, not 2.52; "
            "wp.um: 7.5, not 6.3\n",
            out,
        )


if __name__ == "__main__":
    unittest.main()
