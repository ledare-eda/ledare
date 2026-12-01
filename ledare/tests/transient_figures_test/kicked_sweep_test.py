# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The transistor's sweep, as `bazel run
//ledare/tests/transient_figures_test:kicked_sweep` runs it, from the file of
arguments that its target writes: a schematic_only sweep, which simulates
the pool of its activity for the voltage check, counts its `volts` as the
block's voltage test holds them, its gate's quantities within the block's
own figure for its core devices' transients, so that it reads "ok", where
without the figure the node that kicks them, `g`, would be one shortfall
(decided by the user on commit ca077a802); and the record keeps the check's own
report, its items over their figures as the check measured them."""

from __future__ import annotations

import contextlib
import io
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format

from ledare.runfiles import own_path
from ledare.sweep import sweep, sweep_pb2

# The sweep's arguments, in the runfiles of `:kicked_sweep`, which BUILD
# gives the test (`<name>_sweep_arguments`, ledare/ledare.bzl).
_ARGUMENTS = own_path("ledare/tests/transient_figures_test/kicked_sweep_arguments.args")

# The schematic alone, its spec's one test, which simulates nothing but
# reads the layout's area, which the sweep draws in process, and the checks
# that read the pool that it simulates for them.
_PLAN = sweep_pb2.Sweep(pdk="sky130A", tests=["test_area"], schematic_only=True)
_PLAN.variants.add(name="base")


class KickedSweepTest(unittest.TestCase):
    def test_volts_counts_as_the_voltage_test_holds_them(self) -> None:
        directory = Path(tempfile.mkdtemp())
        plan = directory / "sweep.txtpb"
        plan.write_text(text_format.MessageToString(_PLAN))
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
        self.assertEqual(status, 0, printed.getvalue())
        lines = printed.getvalue().splitlines()
        (header,) = [line for line in lines if line.startswith("variant ")]
        (base,) = [line for line in lines if line.startswith("base ")]
        # The size's heading is two words, its value one.
        column = header.replace("size µm", "size").split().index("volts")
        self.assertEqual(base.split()[column], "ok", printed.getvalue())
        # The record keeps the report that the check measured, its gate's
        # items over 1.95 V, which no figure held: one shortfall, `g`.
        report = text_format.Parse(
            (output / "report.txtpb").read_text(), sweep_pb2.SweepReport()
        )
        (variant,) = report.variants
        self.assertEqual(
            sorted(f.item for f in variant.voltages.transients if f.over),
            ["M1: V_GB", "M1: V_GD", "M1: V_GS"],
        )
        self.assertEqual(
            sweep.shortfalls("voltages", variant.voltages, {}), ["g: overshoot"]
        )


if __name__ == "__main__":
    unittest.main()
