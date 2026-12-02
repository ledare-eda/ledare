# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The buffer's sweep, as `bazel run //blocks/buffer:buffer_sweep` runs
it, from the file of arguments that the buffer's target writes: a variant
that widens the second stage past `inverter_x3` places a cell that no
target declares, which the sweep reports, as the buffer's children test
would name it, and checks all the same; one whose first stage is at
`inverter_x3`'s parameters, its widths, its well tap between the rows and
its statements of single cuts on sky130A, places a declared child's cell,
and reports none. And, as a
schematic_only sweep runs what needs no layout of the sign-off checks, the
voltages and the resistor currents from the pool that it simulates for them,
the electromigration check's, which ledare.bzl gives it (`--pool-check`),
and the well bias, which sky130A answers unchecked. And the binary runs
the sweep's command line through its main module, ledare/sweep/main.py,
which holds BLAS and OpenMP to one thread."""

from __future__ import annotations

import contextlib
import io
import subprocess
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from blocks.inverter.inverter_pb2 import InverterParameters
from ledare import block as block_lib
from ledare.runfiles import own_path
from ledare.sweep import sweep, sweep_pb2

INVERTER_X3 = block_lib.load("//blocks/buffer:inverter_x3")

# The buffer's sweep's arguments, in the runfiles of `:buffer_sweep`,
# which BUILD gives the test (`<name>_sweep_arguments`, ledare/ledare.bzl).
_ARGUMENTS = own_path("blocks/buffer/buffer_sweep_arguments.args")

# The binary itself, whose main module, ledare/sweep/main.py, names the
# sweep's module by a string that only running it checks.
_BINARY = own_path("blocks/buffer/buffer_sweep")

# The schematics only, and the one test that simulates nothing, the area
# of the layout that the layout generator draws; and of the sign-off checks
# those that need no layout, which simulate the pool of the buffer's
# activity. The first stage at inverter_x3's parameters takes all of them,
# its statements of single cuts too, which a declared child's are.
_PLAN = sweep_pb2.Sweep(pdk="sky130A", tests=["test_area"], schematic_only=True)
_PLAN.variants.add(name="base")
_PLAN.variants.add(
    name="second_wide", parameters="second { wn { um: 3.0 } wp { um: 7.5 } }"
)
_PLAN.variants.add(
    name="first_x3",
    parameters="first { "
    + text_format.MessageToString(
        INVERTER_X3.parameters("sky130A", InverterParameters), as_one_line=True
    )
    + " }",
)
_SWEEP = text_format.MessageToString(_PLAN)


class SweepBufferTest(unittest.TestCase):
    def test_a_wider_second_stage_is_undeclared(self) -> None:
        directory = Path(tempfile.mkdtemp())
        plan = directory / "sweep.txtpb"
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
            (output / "report.txtpb").read_text(), sweep_pb2.SweepReport()
        )
        base, wide, first = report.variants
        self.assertEqual(
            list(wide.undeclared),
            [
                sweep_pb2.UndeclaredInstance(
                    instance="X2",
                    generator="blocks.inverter.inverter:inverter",
                    child="second",
                    target="//blocks/buffer:inverter_x3",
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
            # The checks that read the pool and need no layout, from the
            # pool that the sweep simulated for them; not the high-voltage
            # wells, which read the drawn marker; the well bias, which
            # sky130A answers unchecked, against Ledare's estimate of it; the
            # device sizes, which read the circuit too; and the MOS
            # capacitors' gate area and the speed-critical fanout, against
            # Ledare's estimates too.
            self.assertEqual(variant.voltages.error, "")
            self.assertEqual(list(variant.voltages.activities), ["cycling"])
            self.assertEqual(variant.resistor_currents.error, "")
            self.assertFalse(variant.HasField("high_voltage_wells"))
            self.assertEqual(
                list(variant.signoff.checked),
                [
                    "well_bias",
                    "device_sizes",
                    "mos_capacitor_area",
                    "speed_critical_fanout",
                ],
            )
            self.assertEqual(
                [e.estimate for e in variant.signoff.estimated],
                [
                    "estimated_well_bias",
                    "estimated_mos_capacitor_area",
                    "estimated_speed_critical_fanout",
                ],
            )
        self.assertGreater(
            wide.schematic.expectations[0].worst.value,
            base.schematic.expectations[0].worst.value,
        )
        out = printed.getvalue()
        header = next(line for line in out.splitlines() if line.startswith("variant"))
        self.assertIn("undeclared", header.split())
        self.assertEqual(header.split()[7:10], ["em", "signoff", "volts"])
        self.assertIn(
            "  second_wide: X2: made by blocks.inverter.inverter:inverter at "
            "parameters that are no child's: they differ from second "
            "(//blocks/buffer:inverter_x3)'s in wn.um: 3.0, not 2.52; "
            "wp.um: 7.5, not 6.3\n",
            out,
        )

    def test_the_binary_runs_the_sweeps_command_line(self) -> None:
        files = runfiles.Create()
        binary = files.Rlocation(_BINARY) if files is not None else None
        self.assertIsNotNone(binary)
        assert binary is not None
        done = subprocess.run(
            [binary, "--help"], capture_output=True, text=True, check=False
        )
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("Checks variants of a block's parameters", done.stdout)


if __name__ == "__main__":
    unittest.main()
