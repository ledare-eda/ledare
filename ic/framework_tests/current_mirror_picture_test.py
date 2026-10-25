"""Picture expansion, editing and lowering regressions on the current mirror.

Vary finger width, gate pitch and output split, as the block's qualified
variants do, on both PDKs, with the block's m2 collector and the fixture's
m3 one (current_mirror_case.py).
"""

import unittest
from collections import Counter
from collections.abc import Iterator, Sequence

from ic.blocks.current_mirror import current_mirror_layout
from ic.blocks.current_mirror.current_mirror import current_mirror
from ic.blocks.current_mirror.current_mirror_layout import ROUTING, place_mirror
from ic.blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParameters
from ic.framework_tests import current_mirror_case
from ic.framework_tests.current_mirror_case import ROUTING_M3
from ic.ledare import built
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

# The block's parameters and its qualified variants' on each PDK, which
# change the row height, the gate pitch and the collector's span
# (ic/blocks/current_mirror/BUILD.bazel), as BUILD passes them, by
# `<name>:<pdk>`.
_PARAMETER_FILES = built.parameter_files()


def cases() -> Iterator[tuple[str, str, CurrentMirrorParameters]]:
    """Each passed: the variant ("base" for the block), the PDK and the
    parameters."""
    for key in _PARAMETER_FILES.keys():
        name, _, pdk = key.partition(":")
        variant = name.removeprefix("current_mirror").removeprefix("_") or "base"
        yield variant, pdk, current_mirror_case.params(_PARAMETER_FILES, key)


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
                    layout = Layout(current_mirror(p, pdk), pdk)
                    native = place_mirror(layout)
                    expansion = expand(parse(picture), native, name="mirror")
                    completed = draw(layout, expansion, native).completed
                    self.assertEqual(completed, ())

    def test_a_nameless_port_beside_straps_takes_their_net(self) -> None:
        # The block's picture names the ports of vss and iin once each,
        # beside their straps; without the names, they take the straps' nets.
        self.assertEqual((ROUTING.count("@vss"), ROUTING.count("@iin")), (1, 1))
        nameless = ROUTING.replace("@vss", "@   ").replace("@iin", "@   ")
        self.assertEqual(nameless.count("@"), ROUTING.count("@"))
        self.assertNotIn("@vss", nameless)
        self.assertNotIn("@iin", nameless)
        misnamed = ROUTING.replace("@vss", "@iin")
        for name, pdk_name, p in cases():
            with self.subTest(pdk=pdk_name, variant=name):
                pdk = pdks.load(pdk_name)
                named = current_mirror_case.build(pdk, p)
                drawn = Layout(current_mirror(p, pdk), pdk)
                native = place_mirror(drawn)
                draw(drawn, expand(parse(nameless), native, name="mirror"), native)
                self.assertEqual(geometry(drawn.cell), geometry(named.cell))
                with self.assertRaisesRegex(PictureError, "@iin is drawn on vss"):
                    expand(parse(misnamed), native, name="mirror")

    def test_accepted_edits_keep_the_routing(self) -> None:
        # Every case on both PDKs; the mirror declares no symmetry.
        for name, pdk_name, p in cases():
            with self.subTest(pdk=pdk_name, variant=name):
                for layer in current_mirror_case.LAYERS:
                    self.edits_keep_the_routing(pdk_name, p, layer)

    def edits_keep_the_routing(
        self, pdk_name: str, p: CurrentMirrorParameters, layer: str
    ) -> None:
        pdk = pdks.load(pdk_name)
        native = place_mirror(Layout(current_mirror(p, pdk), pdk))

        def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            if layer == "m3":
                # As current_mirror_case.ROUTING_M3 is the block's picture.
                text = picture.formatted()
                self.assertIn("━", text)
                picture = parse(text.replace("━", "═"))
            return expand(picture, native, name="mirror", symmetry=symmetry)

        assert_edits_keep_routing(
            self,
            current_mirror_layout,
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
                layout = Layout(current_mirror(p, pdk), pdk)
                return layout, place_mirror(layout)

            for layer, picture in zip(
                current_mirror_case.LAYERS, (ROUTING, ROUTING_M3)
            ):
                with self.subTest(pdk=pdk_name, variant=name, layer=layer):
                    layout, native = placed()
                    expansion = expand(parse(picture), native, name="mirror")
                    first, renamed = fingerprints(
                        placed, drawn(layout, expansion, native)
                    )
                    self.assertEqual(renamed, first)


if __name__ == "__main__":
    unittest.main()
