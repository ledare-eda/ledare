"""The mirror's pictures are kept formatted, draw without added orders, and
keep their routing through every edit that the edit tools accept, in every
case on both PDKs.

What they draw is pinned by the block's layout golden and by
//ic/ledare/layout/routing:mirror_golden_test, which draws the m3 output and
dummies too.
"""

import textwrap
import unittest
from collections import Counter
from collections.abc import Sequence

from ic.blocks.current_mirror import current_mirror_picture
from ic.blocks.current_mirror.current_mirror import current_mirror
from ic.blocks.current_mirror.current_mirror_layout import draw_mirror, place_mirror
from ic.blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParams
from ic.blocks.current_mirror.current_mirror_picture import (
    ROUTING,
    ROUTING_M3,
    routing,
)
from ic.blocks.current_mirror.layout_cases import CASES, params
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, NativeRows
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    PictureError,
    Symmetry,
    draw,
    expand,
    parse,
)
from ic.ledare.layout.routing.pictures.testing import (
    Composition,
    assert_edits_keep_routing,
)
from ic.ledare.layout.routing.renaming import drawn, fingerprints
from ic.ledare.pdk import pdk as pdks


def geometry(
    cell: Cell,
) -> tuple[Counter[tuple[str, Rect, str]], Counter[tuple[str, str, Rect]]]:
    shapes = Counter((s.layer, s.rect, s.net) for s in cell.shapes)
    pins = Counter((p.net, p.layer, p.rect) for p in cell.pins)
    return shapes, pins


# How many edits the tools accept on each picture, and what they do.
EDITS = """
ROUTING
  ROUTING: 76 same
ROUTING_M3
  ROUTING_M3: 76 same
"""


class MirrorPictureTest(unittest.TestCase):
    def test_pictures_are_kept_formatted(self) -> None:
        for picture in (ROUTING, ROUTING_M3):
            source = textwrap.dedent(picture).strip("\n") + "\n"
            self.assertEqual(parse(picture).formatted(), source)

    def test_the_pictures_orders_suffice(self) -> None:
        # draw() completes no order from the lowering's proof.
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)
            for name, w, l, count, ratio in CASES:
                with self.subTest(pdk=pdk_name, variant=name):
                    for picture in (ROUTING, ROUTING_M3):
                        block = current_mirror(params(w, l, count, ratio), pdk)
                        layout = Layout(block, pdk)
                        native = place_mirror(layout)
                        expansion = expand(parse(picture), native, name="mirror")
                        completed = draw(layout, expansion, native).completed
                        self.assertEqual(completed, ())

    def test_a_nameless_port_beside_straps_takes_their_net(self) -> None:
        pdk = pdks.load("gf180mcuD")
        p = params(*CASES[0][1:])
        named = Layout(current_mirror(p, pdk), pdk)
        draw_mirror(named)
        nameless = ROUTING.replace("@vss", "@   ").replace("@iin", "@   ")
        drawn = Layout(current_mirror(p, pdk), pdk)
        native = place_mirror(drawn)
        draw(drawn, expand(parse(nameless), native, name="mirror"), native)
        self.assertEqual(geometry(drawn.cell), geometry(named.cell))
        with self.assertRaisesRegex(PictureError, "@iin is drawn on vss"):
            expand(parse(ROUTING.replace("@vss", "@iin")), native, name="mirror")

    def test_accepted_edits_keep_the_routing(self) -> None:
        # Every case on both PDKs; the mirror declares no symmetry.
        for pdk_name in ("gf180mcuD", "sky130A"):
            for name, *case in CASES:
                with self.subTest(pdk=pdk_name, variant=name):
                    self.edits_keep_the_routing(pdk_name, params(*case))

    def edits_keep_the_routing(self, pdk_name: str, p: CurrentMirrorParams) -> None:
        pdk = pdks.load(pdk_name)
        native = place_mirror(Layout(current_mirror(p, pdk), pdk))

        def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            return expand(picture, native, name="mirror", symmetry=symmetry)

        assert_edits_keep_routing(
            self,
            current_mirror_picture,
            [
                (Composition(("ROUTING",)), routing("m2")),
                (Composition(("ROUTING_M3",)), routing("m3")),
            ],
            expanded,
            expected=EDITS,
        )

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the graph the same whatever its objects are
        # called (ic/ledare/layout/routing/renaming.py).
        p = params(*CASES[0][1:])
        for pdk_name in ("gf180mcuD", "sky130A"):
            pdk = pdks.load(pdk_name)

            def placed() -> tuple[Layout, NativeRows]:
                layout = Layout(current_mirror(p, pdk), pdk)
                return layout, place_mirror(layout)

            for layer in ("m2", "m3"):
                with self.subTest(pdk=pdk_name, layer=layer):
                    layout, native = placed()
                    expansion = expand(routing(layer), native, name="mirror")
                    first, renamed = fingerprints(
                        placed, drawn(layout, expansion, native)
                    )
                    self.assertEqual(renamed, first)


if __name__ == "__main__":
    unittest.main()
