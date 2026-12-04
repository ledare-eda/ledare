# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The power switch's layout, drawn from its stick diagram
(power_switch.stk), on both PDKs: the cells that its layout actions drew,
their substrate tie of vss and a pin of each port; and its diagram's own
widths, its front end and the rows' placement run in the test's process at
parameters that no target declares, a sweep's: a width that the
parameters leave unset is the least, and one of 0 or less, which once
stood for unset, is refused.

What the layout draws is pinned by the block's layout golden. The tests of
Ledare that use the switch's diagram are in framework_tests.

    power_switch_layout_test --cells=<pdk>=<rlocation>
        ... --diagram=<rlocation>
        --descriptors=<rlocation> --stick-declarations=<rlocation>
        --stick-expand=<rlocation> --pdk-descriptors=<rlocation>
        --place-rows=<rlocation>
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
import tempfile
import unittest
from functools import cache
from pathlib import Path

from python.runfiles import runfiles

from blocks.power_switch.power_switch_pb2 import PowerSwitchParameters
from ledare import block as block_lib
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, from_library
from ledare.layout.drawers import diagram_drawer
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.rows.placed_pb2 import Rows
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing
from ledare.units_pb2 import Length

POWER_SWITCH = block_lib.load("//blocks/power_switch:power_switch")
power_switch = POWER_SWITCH.generator

_PDKS = POWER_SWITCH.processes
_BLOCK = "//blocks/power_switch:power_switch"


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """The test's files, from its arguments: each PDK's cells as the layout
    action wrote them, and the diagram and Stick's and the rows' programs."""

    cells: dict[str, Path] = {}
    diagram: diagram.Diagram
    programs: diagram.Programs
    place_rows: Path


@cache
def _drawn(name: str) -> Cell:
    """The cell that the layout action drew on `name`."""
    return from_library(cell_pb2.Library.FromString(_Files.cells[name].read_bytes()))


def _placed(name: str, p: PowerSwitchParameters) -> tuple[Declarations, Rows]:
    """The rows that the diagram declares at `p` on `name`, placed by
    `place_rows` as the layout's actions place them, before anything is
    expanded or lowered: a DiagramError where the front end refuses the
    parameters."""
    pdk = pdk_testing.load(name)
    block = power_switch(p, pdk)
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        variant = diagram.variant_files(block, pdk, p, work, "power_switch")
        declared, statements = work / "declarations.binpb", work / "statements.binpb"
        diagram.declarations(
            _Files.programs, _Files.diagram, variant, declared, statements
        )
        parameters_text = diagram_drawer.parameters_text(
            variant, p, work / "parameters.txtpb"
        )
        rows_out = work / "rows.binpb"
        ran = subprocess.run(
            [
                str(_Files.place_rows),
                f"--block={_BLOCK}",
                f"--pdk={name}",
                f"--diagram={_Files.diagram.path}",
                f"--descriptors={_Files.diagram.descriptors}",
                f"--parameters-text={parameters_text}",
                f"--parameters={variant.parameters}",
                f"--circuit={variant.circuit}",
                f"--pdk-descriptor={variant.descriptor}",
                f"--declarations={declared}",
                f"--statements={statements}",
                f"--output={rows_out}",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        if ran.returncode != 0:
            raise AssertionError(
                f"place_rows failed ({ran.returncode}) on {name}:\n{ran.stderr}"
            )
        return (
            Declarations.FromString(declared.read_bytes()),
            Rows.FromString(rows_out.read_bytes()),
        )


def _rail_widths(declarations: Declarations) -> dict[str, int]:
    """The rails' widths that the rows' declarations state, by tap row."""
    return {
        row.taps.name: row.taps.rail_width.int
        for frame in declarations.frames
        for row in frame.rows
        if row.HasField("taps") and row.taps.rail_width.WhichOneof("value") == "int"
    }


def _rail_height(rows: Rows, name: str) -> int:
    """The placed rail's height in nm of tap row `name`."""
    (row,) = [r for r in rows.rows if r.name == name]
    assert row.HasField("rail")
    rect = row.rail.shape.rect
    return rect.y1 - rect.y0


class SubstrateTieTest(unittest.TestCase):
    def test_its_substrate_is_tied_to_vss_by_a_row_of_its_taps(self) -> None:
        # Its transistors are PMOS, in their n-well, so no row of theirs
        # ties the substrate: the diagram's `vss_tie`, a rail of the
        # ground port vss, which no transistor's bulk is, is a row of the
        # substrate's taps (decisions/rows.md, "Taps are rows. ..."): p+
        # taps outside every n-well, across the rows, its rail vss's pin,
        # above the rows' top well tap.
        for name in _PDKS:
            with self.subTest(pdk=name):
                cell = _drawn(name)
                wells = [s.rect for s in cell.shapes if s.layer == "nwell"]
                implants = [s.rect for s in cell.shapes if s.layer == "pplus"]
                taps = [
                    s.rect for s in cell.shapes if s.layer == "tap" and s.net == "vss"
                ]
                self.assertTrue(taps)
                for tap in taps:
                    self.assertFalse(any(tap.overlaps(w) for w in wells), tap)
                    self.assertTrue(any(i.contains(tap) for i in implants), tap)
                wells_top = max(w.y1 for w in wells)
                self.assertTrue(all(tap.y0 > wells_top for tap in taps))
                (pin,) = [pin for pin in cell.pins if pin.net == "vss"]
                self.assertEqual(pin.layer, "m1")
                self.assertTrue(any(pin.rect.overlaps(tap) for tap in taps))

    def test_a_pin_of_each_port(self) -> None:
        # sleep's and vdd's columns up to the top edge, vvdd's down to the
        # bottom edge, and vss's tie rail whole.
        for name in _PDKS:
            with self.subTest(pdk=name):
                self.assertEqual(
                    {(pin.net, pin.layer) for pin in _drawn(name).pins},
                    {("sleep", "m3"), ("vdd", "m3"), ("vvdd", "m3"), ("vss", "m1")},
                )


class WidthsTest(unittest.TestCase):
    def test_unset_widths_are_the_least(self) -> None:
        # The parameters' widths, 1.5 um on both PDKs, size the rail
        # between the rows (`rail(..., width = p().rail_width)`); a sweep
        # that clears them (`clear` in ledare/sweep/sweep.proto) draws the
        # rail at its least, which the rows place with no width stated.
        for name in _PDKS:
            with self.subTest(pdk=name):
                p = POWER_SWITCH.parameters(name, PowerSwitchParameters)
                declared, rows = _placed(name, p)
                self.assertEqual(_rail_widths(declared), {"mid": 1500})
                self.assertEqual(_rail_height(rows, "mid"), 1500)
                p.ClearField("wire_width")
                p.ClearField("rail_width")
                declared, rows = _placed(name, p)
                self.assertEqual(_rail_widths(declared), {})
                self.assertLess(_rail_height(rows, "mid"), 1500)

    def test_a_width_of_zero_or_less_is_refused(self) -> None:
        # Its `require`s, which its front end checks in the variant before
        # it declares any row: a width of 0 once stood for unset.
        for name in _PDKS:
            for field, nm in (("wire_width", 0), ("rail_width", -1000)):
                with self.subTest(pdk=name, field=field):
                    p = POWER_SWITCH.parameters(name, PowerSwitchParameters)
                    getattr(p, field).CopyFrom(Length(nm=nm))
                    with self.assertRaises(diagram.DiagramError) as raised:
                        _placed(name, p)
                    self.assertEqual(raised.exception.stage, "declarations")
                    self.assertRegex(
                        str(raised.exception),
                        re.escape(
                            f"{field} is the least where it is unset, and more than 0 "
                            "where it is set"
                        ),
                    )


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--cells", action="append", default=[], help="pdk=rlocation")
    p.add_argument("--diagram", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--place-rows", required=True)
    args, rest = p.parse_known_args(argv[1:])
    for item in args.cells:
        pdk, _, rlocation = item.partition("=")
        _Files.cells[pdk] = _runfile(rlocation)
    _Files.diagram = diagram.Diagram(
        _runfile(args.diagram), _runfile(args.descriptors), tuple(_PDKS), _BLOCK
    )
    _Files.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
    )
    _Files.place_rows = _runfile(args.place_rows)
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
