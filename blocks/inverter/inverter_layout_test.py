# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The inverter's well tap between its rows (`well_tap_between_rows`, its
stick diagram's `well` rail), which only a parent's variant sets, on the
PDK that needs it: drawn from its diagram in the test's process, it draws
on each PDK, and holds the PMOS nearer its taps than its one tap row does,
which at inverter_x3's widths on sky130A is beyond 6 um, so that the rows
refuse the diagram without it there.

What the layout draws at the inverter's own parameters is pinned by its
layout golden, and with the well tap on sky130A by inverter_x3's, in the
buffer's package, whose sign-off test holds it to sky130A's 6 um.

    inverter_layout_test --diagram=<rlocation> --descriptors=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from blocks.inverter.inverter_pb2 import InverterParameters
from ledare import block
from ledare.layout.drawers import diagram_drawer
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.signoff import report_pb2
from ledare.toolbox.signoff.program import measuring

INVERTER = block.load("//blocks/inverter:inverter")
inverter = INVERTER.generator

_BLOCK = "//blocks/inverter:inverter"

# inverter_x3's widths in um, NMOS and PMOS, by PDK: three times the
# inverter's on gf180mcuD and its earlier ones on sky130A, as the buffer's
# BUILD.bazel gives them.
_X3_WIDTHS = {"gf180mcuD": (3.0, 7.5), "sky130A": (2.52, 6.3)}


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """What draws the diagram in the test's process, from its arguments."""

    layout: diagram_drawer.DiagramLayout


def _tap_distances(
    drawn: diagram_drawer.DrawnLayout, pdk: pdk_lib.Pdk
) -> list[report_pb2.SignoffFinding]:
    """The tap distance's findings of `drawn`, as the sign-off program
    writes them in its report; the check's error where it couldn't
    measure the cell."""
    found = measuring.measure(
        drawn.cell.library(pdk.name), drawn.schematic.package, pdk
    )
    for error in found.errors:
        if error.hazard == "tap_distance":
            raise AssertionError(error.reason)
    return [f for f in found.findings if f.hazard == "tap_distance"]


class WellTapTest(unittest.TestCase):
    def test_a_well_tap_between_the_rows_draws_on_each_pdk(self) -> None:
        # inverter_x3's widths (blocks/buffer/BUILD.bazel), where its
        # PMOS's one tap row holds it furthest from a tap: with the well tap,
        # nearer its taps on each PDK; without it, further on gf180mcuD, and
        # on sky130A 6.575 um away, beyond its 6 um, which the rows refuse.
        for name in INVERTER.processes:
            with self.subTest(name):
                pdk = pdk_testing.load(name)
                p = INVERTER.parameters(name, InverterParameters)
                p.wn.um, p.wp.um = _X3_WIDTHS[name]
                worst: dict[bool, float] = {}
                for well in (True, False):
                    p.well_tap_between_rows = well
                    if name == "sky130A" and not well:
                        with self.assertRaisesRegex(
                            diagram.DiagramError,
                            r"is 6\.575 um from .* sky130A allows 6 um",
                        ):
                            _Files.layout.draw(p, pdk)
                        continue
                    drawn = _Files.layout.draw(p, pdk)
                    self.assertEqual(
                        'tap("vdd", name="well")' in drawn.describe(), well
                    )
                    (finding,) = _tap_distances(drawn, pdk)
                    self.assertEqual(finding.item, "MP")
                    self.assertLessEqual(finding.value, finding.limit)
                    worst[well] = finding.value
                if False in worst:
                    self.assertLess(worst[True], worst[False])


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--diagram", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--draw", required=True)
    args, rest = p.parse_known_args(argv[1:])
    _Files.layout = diagram_drawer.DiagramLayout(
        inverter,
        diagram.Diagram(
            _runfile(args.diagram),
            _runfile(args.descriptors),
            INVERTER.processes,
            _BLOCK,
        ),
        diagram.Programs(
            _runfile(args.stick_declarations),
            _runfile(args.stick_expand),
            _runfile(args.pdk_descriptors),
            _runfile(args.draw),
        ),
    )
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
