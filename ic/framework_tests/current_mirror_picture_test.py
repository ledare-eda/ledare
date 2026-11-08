"""Picture expansion, editing and lowering regressions on the current mirror.

Vary finger width, gate pitch and output split, as the block's qualified
variants do, on both PDKs, with the block's m2 collector and the fixture's
m3 one (current_mirror_case.py), and each case's picture: the plain one,
or with dummies at the row's ends where its parameters ask for them.
"""

import unittest
from collections import Counter
from collections.abc import Iterator, Sequence

from ic.blocks.current_mirror import (
    current_mirror_layout,
    current_mirror_length0p9_parameters,
    current_mirror_length1p1_parameters,
    current_mirror_parameters,
    current_mirror_ratio1_parameters,
    current_mirror_width3p6_parameters,
    current_mirror_width4p4_parameters,
)
from ic.blocks.current_mirror.current_mirror import current_mirror
from ic.blocks.current_mirror.current_mirror_layout import (
    ROUTING,
    ROUTING_DUMMIED,
    place_mirror,
)
from ic.blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParameters
from ic.framework_tests import current_mirror_case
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
    Expand,
    assert_edits_keep_routing,
)
from ic.ledare.layout.routing.renaming import drawn, fingerprints
from ic.ledare.pdk import pdk as pdks

# The block's parameters and its qualified variants' on each PDK, which
# change the row height, the gate pitch and the collector's span
# (ic/blocks/current_mirror/BUILD.bazel), from their parameters libraries,
# by the variant's name ("base" for the block).
_VARIANTS = {
    "base": current_mirror_parameters,
    "width3p6": current_mirror_width3p6_parameters,
    "width4p4": current_mirror_width4p4_parameters,
    "length0p9": current_mirror_length0p9_parameters,
    "length1p1": current_mirror_length1p1_parameters,
    "ratio1": current_mirror_ratio1_parameters,
}


def cases() -> Iterator[tuple[str, str, CurrentMirrorParameters]]:
    """Each case: the variant, the PDK and the parameters."""
    for variant, library in _VARIANTS.items():
        for pdk in library.PROCESSES:
            yield variant, pdk, library.parameters(pdk)


def geometry(
    cell: Cell,
) -> tuple[Counter[tuple[str, Rect, str]], Counter[tuple[str, str, Rect]]]:
    shapes = Counter((s.layer, s.rect, s.net) for s in cell.shapes)
    pins = Counter((p.net, p.layer, p.rect) for p in cell.pins)
    return shapes, pins


def picture(p: CurrentMirrorParameters) -> str:
    """The picture that the block draws from `p`."""
    return ROUTING_DUMMIED if p.dummies else ROUTING


# How many edits the tools accept on each picture, and what they do.
EDITS = """
ROUTING
  ROUTING: 76 same
ROUTING_DUMMIED
  ROUTING_DUMMIED: 92 same
"""


class MirrorPictureTest(unittest.TestCase):
    def test_the_pictures_orders_suffice(self) -> None:
        # draw() completes no order from the lowering's proof.
        for name, pdk_name, p in cases():
            pdk = pdks.load(pdk_name)
            with self.subTest(pdk=pdk_name, variant=name):
                for text in (picture(p), picture(p).replace("━", "═")):
                    layout = Layout(current_mirror(p, pdk), pdk)
                    native = place_mirror(layout, p.dummies)
                    expansion = expand(parse(text), native, name="mirror")
                    completed = draw(layout, expansion, native).completed
                    self.assertEqual(completed, ())

    def test_a_nameless_port_beside_straps_takes_their_net(self) -> None:
        # The block's pictures name the port of iin once, beside its
        # straps, and the plain one vss's too; without the names, they take
        # the straps' nets. The dummied picture's vss pin is its strap's.
        self.assertEqual((ROUTING.count("@vss"), ROUTING.count("@iin")), (1, 1))
        self.assertEqual(
            (ROUTING_DUMMIED.count("@vss↕"), ROUTING_DUMMIED.count("@iin")), (1, 1)
        )
        for name, pdk_name, p in cases():
            with self.subTest(pdk=pdk_name, variant=name):
                text = picture(p)
                nameless = text.replace("@iin", "@   ")
                if not p.dummies:
                    nameless = nameless.replace("@vss", "@   ")
                self.assertEqual(nameless.count("@"), text.count("@"))
                self.assertNotIn("@iin", nameless)
                pdk = pdks.load(pdk_name)
                named = current_mirror_case.build(pdk, p)
                drawn = Layout(current_mirror(p, pdk), pdk)
                native = place_mirror(drawn, p.dummies)
                draw(drawn, expand(parse(nameless), native, name="mirror"), native)
                # G13 finishes the cell after picture lowering. Compare
                # both completed drawings, including its added metal.
                self.assertEqual(geometry(drawn.finish()), geometry(named.cell))
                # Named iin, the dummied picture's vss strap joins the nets.
                misnamed = text.replace("@vss", "@iin")
                refused = (
                    r"one conductor joins nets \['iin', 'vss'\]"
                    if p.dummies
                    else "@iin is drawn on vss"
                )
                with self.assertRaisesRegex(PictureError, refused):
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
        # The plain picture over the case's row; the dummied one over the
        # unity mirror's with a dummy at each end, which ends on M2's
        # drains, as it must (current_mirror_layout.py), on the case's PDK.
        pdk = pdks.load(pdk_name)
        unity = current_mirror_ratio1_parameters.parameters(pdk_name)
        unity.dummies = 1
        natives = {
            0: place_mirror(Layout(current_mirror(p, pdk), pdk)),
            1: place_mirror(Layout(current_mirror(unity, pdk), pdk), 1),
        }

        def expander(dummies: int) -> Expand:
            def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
                if layer == "m3":
                    # As current_mirror_case.ROUTING_M3 is the block's picture.
                    text = picture.formatted()
                    self.assertIn("━", text)
                    picture = parse(text.replace("━", "═"))
                return expand(
                    picture, natives[dummies], name="mirror", symmetry=symmetry
                )

            return expanded

        plain = Composition(("ROUTING",))
        dummied = Composition(("ROUTING_DUMMIED",))
        assert_edits_keep_routing(
            self,
            current_mirror_layout,
            [(plain, parse(ROUTING)), (dummied, parse(ROUTING_DUMMIED))],
            {plain: expander(0), dummied: expander(1)},
            expected=EDITS,
        )

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the graph the same whatever its objects are
        # called (ic/ledare/layout/routing/renaming.py).
        for name, pdk_name, p in cases():
            pdk = pdks.load(pdk_name)

            def placed() -> tuple[Layout, NativeRows]:
                layout = Layout(current_mirror(p, pdk), pdk)
                return layout, place_mirror(layout, p.dummies)

            for layer, text in zip(
                current_mirror_case.LAYERS,
                (picture(p), picture(p).replace("━", "═")),
            ):
                with self.subTest(pdk=pdk_name, variant=name, layer=layer):
                    layout, native = placed()
                    expansion = expand(parse(text), native, name="mirror")
                    first, renamed = fingerprints(
                        placed, drawn(layout, expansion, native)
                    )
                    self.assertEqual(renamed, first)


if __name__ == "__main__":
    unittest.main()
