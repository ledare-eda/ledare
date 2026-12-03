# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A reproducer of a defect of the lowering's, which the Stick thread is to
fix (its commit bdb566dac holds a MIM capacitor's bottom plate as its decks grow it, a
pad of the plate's own net among what it holds off it): the turned fixture,
`turned`, drawn on gf180mcuD in the test's process with two cuts across x
at every via of its channels, the stubs' and the drops' to the columns
(`cuts = "two_x"`, its parameters' `channel_cuts`). The stubs' vias' pads
stand 1.14 um below the units' feet, within the 1.2 um that MIMTM.1 holds
between the decks' plate, which reaches to the feet, and its own net's
metal, and DRC finds MIMTM.1 four times. It does so with each stub at its
layer's least width, 310 nm as Ledare draws m4 on gf180mcuD, wider than the
leg's 280, and at the leg's width, 280, so the stub's width isn't the
cause; with two cuts across x at the stubs' vias alone, or the lowering's
own choice of cuts, as the fixture draws, it is clean. The test fails
while the defect stands, and is manual, so that `bazel test //...` skips
it:

    bazel test //ledare/tests/capacitor_units_test:turned_two_x_check_test

    turned_two_x_check_test --host=<rlocation> --draw=<rlocation> --descriptors=<rlocation>
        --script=<rlocation>
"""

from __future__ import annotations

import argparse
import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import block, units
from ledare.layout import gds
from ledare.layout.drawers import script_drawer
from ledare.layout.stick import diagram
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing
from ledare.signoff.drc import drc_check
from ledare.tests.capacitor_units_test.units_pb2 import UnitsParameters

turned = block.load("//ledare/tests/capacitor_units_test:turned").generator

_BLOCK = "//ledare/tests/capacitor_units_test:turned"


class _Files:
    """The test's files, from its arguments."""

    host: Path
    draw: Path
    descriptors: Path
    script: Path


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class TurnedTwoXCheckTest(unittest.TestCase):
    def test_two_cuts_across_at_the_channels_vias_pass_drc(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
        layout = script_drawer.ScriptLayout(
            turned,
            diagram.Diagram(
                _Files.script, _Files.descriptors, ("gf180mcuD",), _BLOCK, script=True
            ),
            _Files.host,
            draw_program=_Files.draw,
        )
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        for width in (0, 280):
            with self.subTest(stub_width=width or "the layer's least"):
                parameters = UnitsParameters(
                    unit_width=units.um(5),
                    unit_length=units.um(8),
                    upper="CA CB",
                    lower="CB CA",
                    upper_turn=90,
                    lower_turn=90,
                    channel_cuts="two_x",
                )
                if width:
                    parameters.stub_width.CopyFrom(units.nm(width))
                drawn = layout.draw(parameters, pdk)
                directory = root / f"stub_{width}"
                directory.mkdir(parents=True, exist_ok=True)
                path = directory / "turned.gds"
                gds.write(drawn.cell, Tech(pdk), path)
                report = drc_check.drc_report(pdk, path, directory / "drc")
                found = {
                    r.name or r.description: r.violations
                    for r in report.rules
                    if r.violations
                }
                self.assertEqual(found, {}, f"stub width {width or 'least'}")


def main() -> None:
    parser = argparse.ArgumentParser()
    for flag in ("--host", "--draw", "--descriptors", "--script"):
        parser.add_argument(flag, required=True)
    args, rest = parser.parse_known_args()
    _Files.host = _runfile(args.host)
    _Files.draw = _runfile(args.draw)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.script = _runfile(args.script)
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
