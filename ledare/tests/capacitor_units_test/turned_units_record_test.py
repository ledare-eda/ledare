# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks that cells drawn from rows of capacitor units record their
quarter-turned capacitors (`Cell.turned`) with their turned top plates, and
leave unturned capacitors unrecorded:

- the built `:turned_<pdk>_cells.binpb` records both CA and CB at 90 degrees,
  each with two 8 um x 5 um top plates;
- the built `:two_bit_<pdk>_cells.binpb` records no turned devices;
- a mixed layout drawn in-process via `ScriptLayout` + `draw_for_tests`
  (CA upright in the upper row, CB turned 90 degrees in the lower row, with
  a pinned channel) records CB alone, with two 8 um x 5 um top plates, while
  both CA and CB have two units placed.

    turned_units_record_test --turned=<pdk>=<rlocation> ...
        --two-bit=<pdk>=<rlocation> ... --host=<rlocation> --draw=<rlocation>
        --descriptors=<rlocation> --script=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import block, units
from ledare.layout import cell_pb2
from ledare.layout.cell import from_library
from ledare.layout.drawers import script_drawer
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing
from ledare.tests.capacitor_units_test.units_pb2 import UnitsParameters

turned = block.load("//ledare/tests/capacitor_units_test:turned").generator

_PDKS = ("gf180mcuD", "sky130A")
_BLOCK = "//ledare/tests/capacitor_units_test:turned"


class _Files:
    """The test's files, from its arguments."""

    turned_cells: dict[str, Path] = {}
    two_bit_cells: dict[str, Path] = {}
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


class TurnedUnitsRecordTest(unittest.TestCase):
    def test_built_cells_record_only_quarter_turned_units(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                turned_cell = from_library(
                    cell_pb2.Library.FromString(_Files.turned_cells[pdk].read_bytes())
                )
                self.assertEqual(
                    [(r.device, r.rotation) for r in turned_cell.turned],
                    [("CA", 90), ("CB", 90)],
                )
                for record in turned_cell.turned:
                    self.assertEqual(len(record.plates), 2)
                    for plate in record.plates:
                        self.assertEqual((plate.width, plate.height), (8000, 5000))

                two_bit_cell = from_library(
                    cell_pb2.Library.FromString(_Files.two_bit_cells[pdk].read_bytes())
                )
                self.assertEqual(two_bit_cell.turned, [])

    def test_mixed_upright_and_turned_rows_record_only_the_turned_capacitor(
        self,
    ) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                layout = script_drawer.ScriptLayout(
                    turned,
                    diagram.Diagram(
                        _Files.script, _Files.descriptors, (pdk,), _BLOCK, script=True
                    ),
                    _Files.host,
                    draw_program=_Files.draw,
                )
                parameters = UnitsParameters(
                    unit_width=units.um(5),
                    unit_length=units.um(8),
                    upper="CA CA",
                    lower="CB CB",
                    upper_turn=0,
                    lower_turn=90,
                    channel=units.um(6),
                )
                drawn = layout.draw(parameters, pdk_testing.load(pdk))
                (record,) = drawn.cell.turned
                self.assertEqual((record.device, record.rotation), ("CB", 90))
                self.assertEqual(len(record.plates), 2)
                for plate in record.plates:
                    self.assertEqual((plate.width, plate.height), (8000, 5000))
                self.assertEqual(dict(drawn.drawn), {"CA": 2, "CB": 2})


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--turned", action="append", default=[], help="pdk=rlocation")
    parser.add_argument("--two-bit", action="append", default=[], help="pdk=rlocation")
    for flag in ("--host", "--draw", "--descriptors", "--script"):
        parser.add_argument(flag, required=True)
    args, rest = parser.parse_known_args()
    for item in args.turned:
        pdk, _, rlocation = item.partition("=")
        _Files.turned_cells[pdk] = _runfile(rlocation)
    for item in args.two_bit:
        pdk, _, rlocation = item.partition("=")
        _Files.two_bit_cells[pdk] = _runfile(rlocation)
    _Files.host = _runfile(args.host)
    _Files.draw = _runfile(args.draw)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.script = _runfile(args.script)
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
