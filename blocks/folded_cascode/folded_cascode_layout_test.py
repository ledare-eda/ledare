# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The folded cascode's layout, drawn from its stick diagram
(folded_cascode.stk): each port's pin a strap over the cell's height in the
cell that its layout action drew, and the parameters that the diagram
isn't drawn for, other finger counts and supplies without their width,
refused by its `require`s before any row is declared, drawn in the test's
process.

What the layout draws is pinned by the block's layout golden. The tests of
Ledare that use the diagram are in
framework_tests/private/folded_cascode_stick_test.py.

    folded_cascode_layout_test --cells=<rlocation> --diagram=<rlocation>
        --descriptors=<rlocation> --stick-declarations=<rlocation>
        --stick-expand=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import unittest
from collections import Counter
from collections.abc import Callable
from pathlib import Path

from python.runfiles import runfiles

from blocks.folded_cascode.folded_cascode_pb2 import FoldedCascodeParameters
from ledare import block as block_lib
from ledare.layout import cell_pb2
from ledare.layout.cell import from_library
from ledare.layout.drawers import diagram_drawer
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing

FOLDED_CASCODE = block_lib.load("//blocks/folded_cascode:folded_cascode")
folded_cascode = FOLDED_CASCODE.generator

_PDK = "gf180mcuD"
_BLOCK = "//blocks/folded_cascode:folded_cascode"


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """The test's files, from its arguments: the cells that the layout
    action drew, and what draws the diagram in the test's process."""

    cells: Path
    layout: diagram_drawer.DiagramLayout


def params() -> FoldedCascodeParameters:
    return FOLDED_CASCODE.parameters(_PDK, FoldedCascodeParameters)


class FoldedCascodeLayoutTest(unittest.TestCase):
    def test_each_pin_is_a_strap(self) -> None:
        # Each port's pin is a strap over the cell's height, on m3: one of
        # each input and of out, and a strap each side of the axis of each
        # supply and of ibias; inn's left of the axis and inp's right of it,
        # out's right of it, where x's column, no port, is its image, and
        # ibias's two mirror images about it.
        library = cell_pb2.Library.FromString(_Files.cells.read_bytes())
        cell = from_library(library)
        box = cell.bbox
        self.assertEqual(
            {(pin.layer, pin.rect.y0, pin.rect.y1) for pin in cell.pins},
            {("m3", box.y0, box.y1)},
        )
        self.assertEqual(
            Counter(pin.net for pin in cell.pins),
            Counter({"vdd": 2, "vss": 2, "ibias": 2, "inp": 1, "inn": 1, "out": 1}),
        )
        sides = {
            pin.net: pin.rect.x1 < 0 for pin in cell.pins if pin.net in ("inn", "inp")
        }
        self.assertEqual(sides, {"inn": True, "inp": False})
        (out,) = (pin for pin in cell.pins if pin.net == "out")
        self.assertGreater(out.rect.x0, 0)
        left, right = sorted(
            (pin.rect for pin in cell.pins if pin.net == "ibias"), key=lambda r: r.x0
        )
        self.assertEqual(left.x0 + right.x1, 0)

    def test_refuses_parameters_that_it_isnt_drawn_for(self) -> None:
        # The diagram accesses the quads' and the mirror's drains place by
        # place, and states its single cuts at the contacts that the
        # parameter file's finger counts give, so another number of any
        # device's fingers is refused by its `require`s, which its front end
        # checks before it declares any row, as are supplies without their
        # width.
        pdk = pdk_testing.load(_PDK)

        def fingers(
            field: str, count: int
        ) -> Callable[[FoldedCascodeParameters], None]:
            def change(p: FoldedCascodeParameters) -> None:
                getattr(p, field).fingers = count

            return change

        def tail_ratio(p: FoldedCascodeParameters) -> None:
            p.tail_ratio = 8

        def no_width(p: FoldedCascodeParameters) -> None:
            p.ClearField("supply_width")

        drawn_for = "the diagram is drawn for"
        cases = {
            "input": (fingers("input", 16), drawn_for),
            "load": (fingers("load", 16), drawn_for),
            "n_bias": (fingers("n_bias", 4), drawn_for),
            "p_bias": (fingers("p_bias", 4), drawn_for),
            "n_cascode_bias": (fingers("n_cascode_bias", 4), drawn_for),
            "n_cascode": (fingers("n_cascode", 6), drawn_for),
            "p_cascode": (fingers("p_cascode", 4), drawn_for),
            "tail_ratio": (tail_ratio, drawn_for),
            "supply_width": (no_width, "no supply_width"),
        }
        for name, (change, refusal) in cases.items():
            with self.subTest(name):
                p = params()
                change(p)
                with self.assertRaises(diagram.DiagramError) as raised:
                    _Files.layout.draw(p, pdk)
                self.assertEqual(raised.exception.stage, "declarations")
                self.assertIn(refusal, str(raised.exception))


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--cells", required=True)
    p.add_argument("--diagram", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--draw", required=True)
    args, rest = p.parse_known_args(argv[1:])
    _Files.cells = _runfile(args.cells)
    _Files.layout = diagram_drawer.DiagramLayout(
        folded_cascode,
        diagram.Diagram(
            _runfile(args.diagram),
            _runfile(args.descriptors),
            (_PDK,),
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
