"""The folded cascode's picture, its layout (folded_cascode_layout.py), is
kept formatted, exports each port's pin as a strap over the cell's height,
and the layout refuses finger counts that the picture isn't drawn for and
supplies without their width. The tests of Ledare that use the picture are
in ic/framework_tests/folded_cascode_picture_test.py.
"""

import textwrap
import unittest
from collections import Counter
from collections.abc import Callable

from ic.blocks.folded_cascode import folded_cascode_parameters
from ic.blocks.folded_cascode.folded_cascode import folded_cascode
from ic.blocks.folded_cascode.folded_cascode_layout import (
    ROUTING,
    SYMMETRY,
    draw_folded_cascode,
    place_folded_cascode,
    routing,
)
from ic.blocks.folded_cascode.folded_cascode_pb2 import FoldedCascodeParameters
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.routing.pictures import expand, parse
from ic.ledare.pdk import pdk as pdks

PDK = "gf180mcuD"


def params() -> FoldedCascodeParameters:
    return folded_cascode_parameters.parameters(PDK)


class FoldedCascodeLayoutTest(unittest.TestCase):
    def test_picture_is_kept_formatted(self) -> None:
        source = textwrap.dedent(ROUTING).strip("\n") + "\n"
        self.assertEqual(parse(ROUTING).formatted(), source)

    def test_each_pin_is_a_strap(self) -> None:
        # Each port's pin is a strap over the cell's height, exported whole:
        # one of each input and of out, and a strap each side of the axis of
        # each supply and of ibias. Read from the expansion, which doesn't
        # lower, so that the test needn't draw the layout.
        pdk = pdks.load(PDK)
        native = place_folded_cascode(Layout(folded_cascode(params(), pdk), pdk))
        exports = expand(
            routing(), native, name="folded_cascode", symmetry=SYMMETRY
        ).graph.exports
        self.assertTrue(all(export.run for export in exports))
        self.assertEqual(
            Counter(export.net for export in exports),
            Counter({"vdd": 2, "vss": 2, "ibias": 2, "inp": 1, "inn": 1, "out": 1}),
        )

    def test_refuses_parameters_that_it_isnt_drawn_for(self) -> None:
        # The picture labels each drain of the quads' and the mirror's places
        # on its own, and its columns stand where the parameter file's finger
        # counts put the rows' contacts, so another number of any device's
        # fingers is refused before anything is placed, as are supplies
        # without their width.
        pdk = pdks.load(PDK)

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

        cases = {
            "input": (fingers("input", 16), "is drawn for"),
            "load": (fingers("load", 16), "is drawn for"),
            "n_bias": (fingers("n_bias", 4), "is drawn for"),
            "p_bias": (fingers("p_bias", 4), "is drawn for"),
            "n_cascode_bias": (fingers("n_cascode_bias", 4), "is drawn for"),
            "n_cascode": (fingers("n_cascode", 6), "is drawn for"),
            "p_cascode": (fingers("p_cascode", 4), "is drawn for"),
            "tail_ratio": (tail_ratio, "is drawn for"),
            "supply_width": (no_width, "no supply_width"),
        }
        for name, (change, refusal) in cases.items():
            with self.subTest(name):
                p = params()
                change(p)
                layout = Layout(folded_cascode(p, pdk), pdk)
                with self.assertRaisesRegex(LayoutError, refusal):
                    draw_folded_cascode(p, layout)
                self.assertFalse(layout.cell.shapes)


if __name__ == "__main__":
    unittest.main()
