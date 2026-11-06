"""Picture expansion, editing and lowering on the buck stage
(ic/blocks/buck_stage), whose pictures are two stacked, MP's rows over
MN's in its guard ring, in a second ring on gf180mcuD, and state its
nets' widths: every edit that the edit tools accept keeps its routing,
and it draws the same under other names, on both PDKs.
"""

import unittest
from collections.abc import Sequence

from ic.blocks.buck_stage import buck_stage_layout, buck_stage_parameters
from ic.blocks.buck_stage.buck_stage import buck_stage
from ic.blocks.buck_stage.buck_stage_layout import (
    MN_RING,
    MN_SECOND_RING,
    MP_ROWS,
    place_stage,
)
from ic.blocks.buck_stage.buck_stage_pb2 import BuckStageParameters
from ic.ledare.layout.layout import Layout, NativeRows
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    Symmetry,
    expand,
    parse,
    stack,
)
from ic.ledare.layout.routing.pictures.testing import (
    Composition,
    Expand,
    assert_edits_keep_routing,
)
from ic.ledare.layout.routing.renaming import drawn, fingerprints
from ic.ledare.pdk import pdk as pdks

PDKS = buck_stage_parameters.PROCESSES

# Each PDK's composition: MN's ring on sky130A, its second ring on
# gf180mcuD, as their parameters choose (`second_ring`).
RING = Composition(("MP_ROWS", "MN_RING"))
SECOND_RING = Composition(("MP_ROWS", "MN_SECOND_RING"))
_COMPOSITIONS = {"sky130A": RING, "gf180mcuD": SECOND_RING}
_PICTURES = {RING: (MP_ROWS, MN_RING), SECOND_RING: (MP_ROWS, MN_SECOND_RING)}

# How many edits the tools accept on the pictures, and what they do.
EDITS = """
MP_ROWS + MN_RING
  MP_ROWS: 51 same, 52 misaligned
    moves and swaps: 21 same, 7 misaligned
    tolerated: insert_lines 8: wire.O.upper+2-mid+2 left of wire.W.mid-vdd_lower
  MN_RING: 33 same, 54 misaligned
    moves and swaps: 5 same, 13 misaligned
    tolerated: insert_lines 2: wire.O.mid+1-ringtop+2 left of wire.S.ringtop-bottom
  all alike: 64 same
    moves and swaps: 14 same
MP_ROWS + MN_SECOND_RING
  MP_ROWS: 25 same, 78 misaligned
    moves and swaps: 13 same, 15 misaligned
    tolerated: insert_lines 8: wire.O.upper+2-mid+2 left of wire.W.mid-vdd_lower
  MN_SECOND_RING: 16 same, 70 misaligned
    moves and swaps: 5 same, 13 misaligned
    tolerated: insert_lines 4: wire.O.mid+1-ringtop+2 left of wire.S.ringtop-bottom
  all alike: 64 same
    moves and swaps: 14 same
"""


def _layout(pdk_name: str, p: BuckStageParameters) -> tuple[Layout, NativeRows]:
    pdk = pdks.load(pdk_name)
    layout = Layout(buck_stage(p, pdk), pdk)
    return layout, place_stage(layout, p)


class BuckStagePictureTest(unittest.TestCase):
    def test_accepted_edits_keep_the_routing(self) -> None:
        expanders: dict[Composition, Expand] = {}
        for pdk_name in PDKS:
            p = buck_stage_parameters.parameters(pdk_name)
            _, native = _layout(pdk_name, p)

            def expanded(
                picture: Picture,
                symmetry: Sequence[Symmetry],
                native: NativeRows = native,
                p: BuckStageParameters = p,
            ) -> Expansion:
                return expand(
                    picture,
                    native,
                    name="buck_stage",
                    symmetry=symmetry,
                    techniques=buck_stage_layout.techniques(p),
                )

            expanders[_COMPOSITIONS[pdk_name]] = expanded
        assert_edits_keep_routing(
            self,
            buck_stage_layout,
            [
                (composition, parse(stack(*pictures)))
                for composition, pictures in _PICTURES.items()
            ],
            expanders,
            expected=EDITS,
        )

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws the graph the same whatever its objects are
        # called (ic/ledare/layout/routing/renaming.py), widths included.
        for pdk_name in PDKS:
            with self.subTest(pdk=pdk_name):
                p = buck_stage_parameters.parameters(pdk_name)

                def placed(p: BuckStageParameters = p) -> tuple[Layout, NativeRows]:
                    return _layout(pdk_name, p)

                layout, native = placed()
                expansion = buck_stage_layout.expansion(p, native)
                first, renamed = fingerprints(placed, drawn(layout, expansion, native))
                self.assertEqual(renamed, first)


if __name__ == "__main__":
    unittest.main()
