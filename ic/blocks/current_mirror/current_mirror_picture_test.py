"""The drawn mirror is kept formatted and draws exactly what draw_mirror draws."""

import textwrap
import unittest
from collections import Counter

from ic.blocks.current_mirror.current_mirror import current_mirror
from ic.blocks.current_mirror.current_mirror_layout import draw_mirror, place_mirror
from ic.blocks.current_mirror.current_mirror_picture import (
    ROUTING,
    draw_mirror_picture,
)
from ic.blocks.current_mirror.layout_cases import CASES, params
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.routing.pictures import PictureError, draw, expand, parse
from ic.ledare.pdk import pdk as pdks


def geometry(
    cell: Cell,
) -> tuple[Counter[tuple[str, Rect, str]], Counter[tuple[str, str, Rect]]]:
    shapes = Counter((s.layer, s.rect, s.net) for s in cell.shapes)
    pins = Counter((p.net, p.layer, p.rect) for p in cell.pins)
    return shapes, pins


class MirrorPictureTest(unittest.TestCase):
    def test_picture_is_kept_formatted(self) -> None:
        source = textwrap.dedent(ROUTING).strip("\n") + "\n"
        self.assertEqual(parse(ROUTING).formatted(), source)

    def test_draws_what_the_authored_mirror_draws(self) -> None:
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)
            for name, w, l, count, ratio in CASES:
                with self.subTest(pdk=pdk_name, variant=name):
                    p = params(w, l, count, ratio)
                    authored = Layout(current_mirror(p, pdk), pdk)
                    draw_mirror(authored)
                    drawn = Layout(current_mirror(p, pdk), pdk)
                    # The picture's orders suffice: draw() completes none.
                    self.assertEqual(draw_mirror_picture(drawn).completed, ())
                    self.assertEqual(geometry(drawn.cell), geometry(authored.cell))

    def test_a_nameless_port_beside_straps_takes_their_net(self) -> None:
        pdk = pdks.load("gf180mcuD")
        p = params(*CASES[0][1:])
        named = Layout(current_mirror(p, pdk), pdk)
        draw_mirror_picture(named)
        nameless = ROUTING.replace("@vss", "@   ").replace("@iin", "@   ")
        drawn = Layout(current_mirror(p, pdk), pdk)
        native = place_mirror(drawn)
        draw(drawn, expand(parse(nameless), native, name="mirror"), native)
        self.assertEqual(geometry(drawn.cell), geometry(named.cell))
        with self.assertRaisesRegex(PictureError, "@iin is drawn on vss"):
            expand(parse(ROUTING.replace("@vss", "@iin")), native, name="mirror")


if __name__ == "__main__":
    unittest.main()
