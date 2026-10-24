"""Picture expansion, editing and lowering regressions on the mirror fixture.

Vary finger width, gate pitch and output split on both PDKs, with M2 and M3
collectors, using the routing package's own schematic and pictures.
"""

import unittest
from collections import Counter
from collections.abc import Iterator, Sequence

from ic.ledare.layout.cell import Cell
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, NativeRows
from ic.ledare.layout.routing import mirror_case
from ic.ledare.layout.routing.mirror_case import (
    ROUTING,
    ROUTING_M3,
    Params,
    place_mirror,
    schematic,
)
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


def cases() -> Iterator[tuple[str, str, Params]]:
    # Exercise changes to row height, gate pitch and the collector's span.
    for pdk in ("gf180mcuD", "sky130A"):
        for name, width, length, ratio in (
            ("base", 4000, 1000, 2),
            ("width3p6", 3600, 1000, 2),
            ("width4p4", 4400, 1000, 2),
            ("length0p9", 4000, 900, 2),
            ("length1p1", 4000, 1100, 2),
            ("ratio1", 4000, 1000, 1),
        ):
            yield name, pdk, Params(width_nm=width, length_nm=length, ratio=ratio)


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
"""


class MirrorPictureTest(unittest.TestCase):
    def test_the_pictures_orders_suffice(self) -> None:
        # draw() completes no order from the lowering's proof.
        for name, pdk_name, p in cases():
            pdk = pdks.load(pdk_name)
            with self.subTest(pdk=pdk_name, variant=name):
                for picture in (ROUTING, ROUTING_M3):
                    layout = Layout(schematic(p, pdk), pdk)
                    native = place_mirror(layout)
                    expansion = expand(parse(picture), native, name="mirror")
                    completed = draw(layout, expansion, native).completed
                    self.assertEqual(completed, ())

    def test_a_nameless_port_beside_straps_takes_their_net(self) -> None:
        for name, pdk_name, p in cases():
            with self.subTest(pdk=pdk_name, variant=name):
                pdk = pdks.load(pdk_name)
                named = mirror_case.build(pdk, params=p)
                nameless = ROUTING.replace("@vss", "@   ").replace("@iin", "@   ")
                drawn = Layout(schematic(p, pdk), pdk)
                native = place_mirror(drawn)
                draw(drawn, expand(parse(nameless), native, name="mirror"), native)
                self.assertEqual(geometry(drawn.cell), geometry(named.cell))
                with self.assertRaisesRegex(PictureError, "@iin is drawn on vss"):
                    expand(
                        parse(ROUTING.replace("@vss", "@iin")), native, name="mirror"
                    )

    def test_accepted_edits_keep_the_routing(self) -> None:
        # Every case on both PDKs; the mirror declares no symmetry.
        for name, pdk_name, p in cases():
            with self.subTest(pdk=pdk_name, variant=name):
                for layer in ("m2", "m3"):
                    self.edits_keep_the_routing(pdk_name, p, layer)

    def edits_keep_the_routing(self, pdk_name: str, p: Params, layer: str) -> None:
        pdk = pdks.load(pdk_name)
        native = place_mirror(Layout(schematic(p, pdk), pdk))

        def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            if layer == "m3":
                picture = parse(picture.formatted().replace("━", "═"))
            return expand(picture, native, name="mirror", symmetry=symmetry)

        assert_edits_keep_routing(
            self,
            mirror_case,
            [(Composition(("ROUTING",)), parse(ROUTING))],
            expanded,
            expected=EDITS,
        )

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the graph the same whatever its objects are
        # called (ic/ledare/layout/routing/renaming.py).
        for name, pdk_name, p in cases():
            pdk = pdks.load(pdk_name)

            def placed() -> tuple[Layout, NativeRows]:
                layout = Layout(schematic(p, pdk), pdk)
                return layout, place_mirror(layout)

            for layer in ("m2", "m3"):
                with self.subTest(pdk=pdk_name, variant=name, layer=layer):
                    layout, native = placed()
                    picture = parse(ROUTING if layer == "m2" else ROUTING_M3)
                    expansion = expand(picture, native, name="mirror")
                    first, renamed = fingerprints(
                        placed, drawn(layout, expansion, native)
                    )
                    self.assertEqual(renamed, first)


if __name__ == "__main__":
    unittest.main()
