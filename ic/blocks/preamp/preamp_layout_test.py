"""The preamplifier's pictures, its layout (preamp_layout.py), are kept
formatted, each port's pin is a strap over the cell's height, and the
layout refuses finger counts that the picture isn't drawn for. The tests
of Ledare that use these pictures are in ic/framework_tests.
"""

import textwrap
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.preamp.preamp import preamp
from ic.blocks.preamp.preamp_layout import COLUMNS, ROUTING, draw_preamp, preamp_layout
from ic.blocks.preamp.preamp_pb2 import PreampParameters
from ic.ledare import parameters
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.routing.pictures import parse
from ic.ledare.pdk import pdk as pdks


def params() -> PreampParameters:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation("_main/ic/blocks/preamp/parameters/gf180mcuD.textproto")
    assert path is not None
    return parameters.parse(Path(path).read_text(), PreampParameters)


class PreampLayoutTest(unittest.TestCase):
    def test_pictures_are_kept_formatted(self) -> None:
        for text in (ROUTING, COLUMNS):
            source = textwrap.dedent(text).strip("\n") + "\n"
            self.assertEqual(parse(text).formatted(), source)

    def test_each_pin_spans_the_cell(self) -> None:
        # One m3 strap per net, from the cell's bottom edge to its top: the
        # left one of inn and outn, the right one of inp and outp, ibias's on
        # the axis, and one of each supply on each side.
        cell = preamp_layout.draw(params(), pdks.load("gf180mcuD")).cell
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

    def test_refuses_other_finger_counts(self) -> None:
        # The picture accesses each place's drain of the quad on its own and
        # labels the tail's six drains one by one, so another tail_ratio, or
        # another number of the pair's fingers, is refused before anything
        # is placed.
        pdk = pdks.load("gf180mcuD")
        for name, change in (
            ("tail_ratio 4", lambda p: setattr(p, "tail_ratio", 4)),
            ("input fingers 16", lambda p: setattr(p.input, "fingers", 16)),
        ):
            with self.subTest(name):
                p = params()
                change(p)
                layout = Layout(preamp(p, pdk), pdk)
                with self.assertRaisesRegex(LayoutError, "is drawn for 8 fingers"):
                    draw_preamp(p, layout)
                self.assertFalse(layout.cell.shapes)


if __name__ == "__main__":
    unittest.main()
