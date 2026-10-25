"""The preamplifier's pictures, its layout (preamp_layout.py), are kept
formatted, each port's pin is a strap over the cell's height, the layout
refuses finger counts of the pair that the picture isn't drawn for, and
draws other tail ratios. The tests of Ledare that use these pictures are
in ic/framework_tests.
"""

import textwrap
import unittest

from ic.blocks.preamp import preamp_parameters
from ic.blocks.preamp.preamp import preamp
from ic.blocks.preamp.preamp_layout import COLUMNS, ROUTING, draw_preamp, preamp_layout
from ic.blocks.preamp.preamp_pb2 import PreampParameters
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.routing.pictures import parse
from ic.ledare.pdk import pdk as pdks


def params() -> PreampParameters:
    return preamp_parameters.parameters("gf180mcuD")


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

    def test_refuses_other_finger_counts_of_the_pair(self) -> None:
        # The picture accesses each place's drain of the quad on its own, so
        # another number of the pair's fingers is refused before anything
        # is placed.
        pdk = pdks.load("gf180mcuD")
        p = params()
        p.input.fingers = 16
        layout = Layout(preamp(p, pdk), pdk)
        with self.assertRaisesRegex(LayoutError, "is drawn for 8 fingers"):
            draw_preamp(p, layout)
        self.assertFalse(layout.cell.shapes)

    def test_draws_other_tail_ratios(self) -> None:
        # The tail's drains collect on one track, which the tail's columns
        # land on wherever they stand: a tail of ten or fourteen fingers
        # draws as its twelve do, the cell as wide as the tail's row.
        pdk = pdks.load("gf180mcuD")
        for ratio, width in ((5, 19.46), (7, 25.54)):
            with self.subTest(tail_ratio=ratio):
                p = params()
                p.tail_ratio = ratio
                cell = preamp_layout.draw(p, pdk).cell
                self.assertAlmostEqual(cell.bbox.width / 1000, width)


if __name__ == "__main__":
    unittest.main()
