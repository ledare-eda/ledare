# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The preamplifier's layout, drawn from its stick diagram (preamp.stk):
each port's pin a strap over the cell's height in the cell that its layout
action drew, other finger counts of the pair refused by the diagram before
anything is placed, and other tail ratios drawn from it in the test's
process.

What the layout draws is pinned by the block's layout golden. The tests of
Ledare that use the diagram are in framework_tests.

    preamp_layout_test --cells=<rlocation> --diagram=<rlocation>
        --descriptors=<rlocation> --stick-declarations=<rlocation>
        --stick-expand=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import argparse
import re
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from blocks.preamp.preamp_pb2 import PreampParameters
from ledare import block as block_lib
from ledare.layout import cell_pb2
from ledare.layout.cell import from_library
from ledare.layout.drawers import diagram_drawer
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing

PREAMP = block_lib.load("//blocks/preamp:preamp")
preamp = PREAMP.generator

_PDK = "gf180mcuD"
_BLOCK = "//blocks/preamp:preamp"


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


def params() -> PreampParameters:
    return PREAMP.parameters(_PDK, PreampParameters)


class PreampLayoutTest(unittest.TestCase):
    def test_each_pin_spans_the_cell(self) -> None:
        # One m3 strap per net, from the cell's bottom edge to its top: the
        # left one of inn and outn, the right one of inp and outp, ibias's on
        # the axis, and one of each supply on each side.
        library = cell_pb2.Library.FromString(_Files.cells.read_bytes())
        cell = from_library(library)
        box = cell.bbox
        self.assertEqual(
            sorted((pin.net, pin.layer, pin.rect.y0, pin.rect.y1) for pin in cell.pins),
            sorted(
                (net, "m3", box.y0, box.y1)
                for net in ("ibias", "inn", "inp", "outn", "outp")
                + ("vdd", "vdd", "vss", "vss")
            ),
        )
        left = {pin.net: pin.rect.x1 < 0 for pin in cell.pins if pin.net[-1] in "np"}
        self.assertEqual(left, {"inn": True, "outn": True, "inp": False, "outp": False})
        (ibias,) = (pin for pin in cell.pins if pin.net == "ibias")
        self.assertEqual(ibias.rect.x0 + ibias.rect.x1, 0)

    def test_refuses_other_finger_counts_of_the_pair(self) -> None:
        # The diagram accesses each place's drain of the quad on its own, so
        # another number of the pair's fingers is refused by its `require`,
        # which its front end checks before it declares any row.
        pdk = pdk_testing.load(_PDK)
        for field, value in (("fingers", 16), ("multiplier", 2)):
            with self.subTest(field=field):
                p = params()
                setattr(p.input, field, value)
                with self.assertRaises(diagram.DiagramError) as raised:
                    _Files.layout.draw(p, pdk)
                self.assertEqual(raised.exception.stage, "declarations")
                self.assertRegex(
                    str(raised.exception), re.escape("drawn for 8 fingers")
                )

    def test_draws_other_tail_ratios(self) -> None:
        # The tail's drains collect on one track, which the tail's columns
        # land on wherever they stand: a tail of ten or fourteen fingers
        # draws as its twelve do, the cell as wide as the tail's row.
        pdk = pdk_testing.load(_PDK)
        for ratio, width in ((5, 19.46), (7, 25.54)):
            with self.subTest(tail_ratio=ratio):
                p = params()
                p.tail_ratio = ratio
                cell = _Files.layout.draw(p, pdk).cell
                self.assertAlmostEqual(cell.bbox.width / 1000, width)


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
        preamp,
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
