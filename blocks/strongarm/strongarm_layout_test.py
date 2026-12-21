# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The StrongARM's layout, drawn from its stick diagram (strongarm.stk), in
the cells that its layout actions drew, the block's, whose outputs cross on
three levels, and the variant strongarm_four_tracks's, on four tracks, on
both PDKs: a pin of each port, its inputs' where the parameters state, the
outputs' and the clock's at the top edge and clkb's two at the PMOS row's
ends, mirror images, and each rail one pin from its left edge to its right;
the two crossings in cells of one width, whose pins but the outputs' stand
alike; and a crossing that the diagram doesn't draw refused by its front
end, before anything is placed.

Each target's checks are its own: DRC, LVS, the sign-off checks, the
matching and parasitic-symmetry tests and its golden
(:strongarm_<pdk>_drc, :strongarm_four_tracks_<pdk>_drc, ...). The tests
of Ledare that use the diagram are in framework_tests
(strongarm_stick_test.py).

    strongarm_layout_test --cells=<pdk>:<variant>:<rlocation> ...
        --diagram=<rlocation> --descriptors=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import argparse
import re
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ledare import block as block_lib
from ledare import units
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, from_library
from ledare.layout.drawers import diagram_drawer
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing

STRONGARM = block_lib.load("//blocks/strongarm:strongarm")
strongarm = STRONGARM.generator

_BLOCK = "//blocks/strongarm:strongarm"
_VARIANTS = ("strongarm", "strongarm_four_tracks")


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """The test's files, from its arguments: the cells that the layout
    actions drew, by PDK and variant, and what draws the diagram in the
    test's process."""

    cells: dict[tuple[str, str], Path] = {}
    layout: diagram_drawer.DiagramLayout


def _cell(pdk: str, variant: str) -> Cell:
    """The cell that `variant`'s layout action drew on `pdk`."""
    library = cell_pb2.Library.FromString(_Files.cells[pdk, variant].read_bytes())
    return from_library(library)


class StrongArmLayoutTest(unittest.TestCase):
    def test_draws_the_pins_where_stated_and_the_rails_to_the_edges(self) -> None:
        edges = {
            "inp": "bottom",
            "inn": "bottom",
            "clk": "top",
            "clkb": "top",
            "outp": "top",
            "outn": "top",
        }
        for pdk_name in STRONGARM.processes:
            p = STRONGARM.parameters(pdk_name, StrongArmParameters)
            for variant in _VARIANTS:
                with self.subTest(pdk=pdk_name, variant=variant):
                    cell = _cell(pdk_name, variant)
                    box = cell.bbox
                    offset = units.length_nm(p.input_offset)
                    stated = {"inp": -offset, "inn": offset}
                    for port in ("inp", "inn"):
                        (pin,) = [q for q in cell.pins if q.net == port]
                        self.assertEqual(pin.rect.x0 + pin.rect.x1, 2 * stated[port])
                        self.assertEqual(pin.rect.y0, box.y0)
                    # Each supply's pin is its rail, from the left edge to
                    # the right, a rail as a parent's rows read it.
                    for net in ("vdd", "vss"):
                        (rail,) = [q.rect for q in cell.pins if q.net == net]
                        self.assertEqual((rail.x0, rail.x1), (box.x0, box.x1))
                    # Every port's pins; one a parent joins at an edge has
                    # one, reaching it, but clkb, which has two, its columns
                    # at the ends of the PMOS row, mirror images.
                    self.assertEqual(
                        {q.net for q in cell.pins},
                        {"inp", "inn", "outp", "outn", "clk", "clkb", "vdd", "vss"},
                    )
                    for net, edge in edges.items():
                        pins = [q for q in cell.pins if q.net == net]
                        self.assertEqual(len(pins), 2 if net == "clkb" else 1, net)
                        for pin in pins:
                            reach = (
                                pin.rect.y1 == box.y1
                                if edge == "top"
                                else pin.rect.y0 == box.y0
                            )
                            self.assertTrue(reach, (net, edge))
                    left, right = sorted(
                        (q.rect for q in cell.pins if q.net == "clkb"),
                        key=lambda r: r.x0,
                    )
                    self.assertEqual((left.x0, left.x1), (-right.x1, -right.x0))

    def test_the_crossings_draw_cells_of_one_width_with_their_inputs_alike(
        self,
    ) -> None:
        # The diagram's two crossings differ in the tracks above the vdd
        # rail alone: their cells are as wide, and their pins but the
        # outputs' stand at the same places across, each the same width;
        # the outputs' trunks stand where each crossing's lowering puts
        # them.
        for pdk_name in STRONGARM.processes:
            with self.subTest(pdk=pdk_name):
                three, four = (_cell(pdk_name, v) for v in _VARIANTS)
                self.assertEqual(
                    (three.bbox.x0, three.bbox.x1), (four.bbox.x0, four.bbox.x1)
                )

                def across(cell: Cell) -> list[tuple[str, int, int]]:
                    return sorted(
                        (q.net, q.rect.x0, q.rect.x1)
                        for q in cell.pins
                        if q.net not in ("outp", "outn")
                    )

                self.assertEqual(across(three), across(four))

    def test_refuses_a_crossing_that_it_doesnt_draw(self) -> None:
        # An open enum reads an unknown number, which the diagram's front
        # end refuses where its formulas read it, before any row is
        # declared.
        p = StrongArmParameters()
        p.CopyFrom(STRONGARM.parameters("sky130A", StrongArmParameters))
        setattr(p, "output_crossing", 7)
        with self.assertRaises(diagram.DiagramError) as raised:
            _Files.layout.draw(p, pdk_testing.load("sky130A"))
        self.assertEqual(raised.exception.stage, "declarations")
        self.assertRegex(
            str(raised.exception),
            re.escape("`p().output_crossing` is 7, which"),
        )


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--cells", action="append", required=True)
    p.add_argument("--diagram", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--draw", required=True)
    args, rest = p.parse_known_args(argv[1:])
    for given in args.cells:
        pdk, variant, rlocation = given.split(":", 2)
        _Files.cells[pdk, variant] = _runfile(rlocation)
    _Files.layout = diagram_drawer.DiagramLayout(
        strongarm,
        diagram.Diagram(
            _runfile(args.diagram),
            _runfile(args.descriptors),
            tuple(STRONGARM.processes),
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
