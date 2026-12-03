# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The turned fixture's twin, drawn in the test's process as a tool draws a
script (script_drawer.py, `ScriptLayout`): `turned`'s rows, CA and CB over
CB and CA, units 5 um wide and 8 um long, the upper row's turned 90 and the
lower row's upright. The rows' placement refuses it at `place_rows`, naming
the capacitor and the two rows, as LVS compares one width and one length
for all of a capacitor's units, which a unit turned a quarter has swapped
(docs/proposals/done/expressivity_gaps.md, "Turned units"), where the turned
fixture, every unit turned alike, draws.

    turned_twin_test --host=<rlocation> --descriptors=<rlocation>
        --script=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import block, units
from ledare.layout.drawers import script_drawer
from ledare.layout.errors import LayoutError
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing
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


class TurnedTwinTest(unittest.TestCase):
    def test_units_of_a_capacitor_turned_unalike_are_refused(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                layout = script_drawer.ScriptLayout(
                    turned,
                    diagram.Diagram(
                        _Files.script, _Files.descriptors, (pdk,), _BLOCK, script=True
                    ),
                    _Files.host,
                    draw_program=_Files.draw,
                )
                twin = UnitsParameters(
                    unit_width=units.um(5),
                    unit_length=units.um(8),
                    upper="CA CB",
                    lower="CB CA",
                    upper_turn=90,
                    lower_turn=0,
                )
                with self.assertRaises(LayoutError) as raised:
                    layout.draw(twin, pdk_testing.load(pdk))
                self.assertIn(
                    "place_rows: CA isn't square, but row 'upper' turns its units a "
                    "quarter and row 'lower' doesn't; turn them alike, as LVS compares "
                    "one width and one length for all of its units",
                    str(raised.exception),
                )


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
