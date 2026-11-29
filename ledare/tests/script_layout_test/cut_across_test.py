# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What `cut_across`'s build drew, on each PDK, holds of symmetry across a
script's cut, as subcell_test's cut_paired_test holds a diagram's:

- the flat cell's pins are the block's ports alone, at its edges: none of
  xn or xp, which cross the cut inside it, and none of a subcell's own,
  which the flatten drops;
- its box stands on the axis, as wide on its left as on its right;
- the block's schematic asks for its whole circuit's capacitances and
  resistances alike, and its symmetry test compares the block's own wires
  between the subcells' pins as any wire, each with its image: the
  resistance on xn from M1's drain, in `upper`, to M3's gate, in `lower`,
  through the block's join across the gap, and on vss from M1's source to
  M3's, through its joins of the ground's columns; and the capacitance
  between xn and vss.
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.signoff.symmetry import symmetry_report_pb2

ARGUMENTS = argparse.Namespace()


def _file(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _top(library: cell_pb2.Library) -> cell_pb2.Cell:
    (top,) = [c for c in library.cells if c.name == library.top]
    return top


class CutAcrossTest(unittest.TestCase):
    def test_the_flat_cells_pins_are_the_blocks_ports_alone(self) -> None:
        for pdk in ARGUMENTS.pdks:
            with self.subTest(pdk=pdk):
                cell = _top(
                    cell_pb2.Library.FromString(
                        _file(ARGUMENTS.cells[pdk]).read_bytes()
                    )
                )
                pins = sorted(p.net for p in cell.geometry.pins)
                self.assertEqual(
                    pins, ["inn", "inp", "outn", "outp", "vss", "vss"], pins
                )

    def test_the_box_stands_on_the_axis(self) -> None:
        for pdk in ARGUMENTS.pdks:
            with self.subTest(pdk=pdk):
                cell = _top(
                    cell_pb2.Library.FromString(
                        _file(ARGUMENTS.cells[pdk]).read_bytes()
                    )
                )
                x0 = min(s.rect.x0 for s in cell.geometry.shapes)
                x1 = max(s.rect.x1 for s in cell.geometry.shapes)
                self.assertEqual(-x0, x1)

    def test_the_symmetry_test_compares_the_blocks_wires_across_the_cut(
        self,
    ) -> None:
        for pdk in ARGUMENTS.pdks:
            with self.subTest(pdk=pdk):
                package = circuit_pb2.Package.FromString(
                    _file(ARGUMENTS.circuit[pdk]).read_bytes()
                )
                (module,) = [m for m in package.modules if m.name == package.top]
                asked = [
                    i.mirror_parasitics
                    for i in module.netlist.intents
                    if i.HasField("mirror_parasitics")
                ]
                # The whole circuit's capacitances and resistances, of no
                # nets alone and excluding none.
                self.assertEqual(
                    [
                        (
                            a.capacitance,
                            a.resistance,
                            list(a.nets),
                            len(a.exclude_capacitances),
                        )
                        for a in asked
                    ],
                    [(True, True, [], 0)],
                )
                report = symmetry_report_pb2.SymmetryReport.FromString(
                    _file(ARGUMENTS.symmetry[pdk]).read_bytes()
                )
                self.assertTrue(report.symmetric)
                compared = {(c.quantity, c.mirror) for c in report.comparisons}
                for pair in (
                    (
                        "resistance on xn between M1.d and M3.g",
                        "resistance on xp between M2.d and M4.g",
                    ),
                    (
                        "resistance on vss between M1.s and M3.s",
                        "resistance on vss between M2.s and M4.s",
                    ),
                    (
                        "capacitance between vss and xn",
                        "capacitance between vss and xp",
                    ),
                ):
                    self.assertTrue(
                        pair in compared or pair[::-1] in compared, (pair, compared)
                    )


def _pairs(values: list[str]) -> dict[str, str]:
    return dict(value.split("|", 1) for value in values)


def _main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--cells", action="append", default=[], help="<pdk>|<cells.binpb>"
    )
    parser.add_argument(
        "--symmetry", action="append", default=[], help="<pdk>|<symmetry report>"
    )
    parser.add_argument(
        "--circuit", action="append", default=[], help="<pdk>|<schematic circuit>"
    )
    global ARGUMENTS
    ARGUMENTS, rest = parser.parse_known_args()
    ARGUMENTS.cells = _pairs(ARGUMENTS.cells)
    ARGUMENTS.symmetry = _pairs(ARGUMENTS.symmetry)
    ARGUMENTS.circuit = _pairs(ARGUMENTS.circuit)
    ARGUMENTS.pdks = sorted(ARGUMENTS.cells)
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    _main()
