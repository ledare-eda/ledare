"""What the expansion refuses, draws once or leaves unordered, on the
latch's rows (crossing_cases.py): a collector whose labels name two rows, a
landing with the rail drawn on both sides of it, and two vias that one
column joins."""

from __future__ import annotations

import re
import unittest

from ic.ledare.layout.layout import Layout, NativeRows
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing.pictures import (
    Expansion,
    PictureError,
    draw,
    expand,
    parse,
)
from ic.ledare.layout.routing.pictures import expansion as expansions
from ic.ledare.layout.routing.pictures.crossing_cases import CASES
from ic.ledare.pdk import pdk as pdks


def _rows() -> NativeRows:
    """The latch's rows: vdd's tap, pmos, nmos, vss's tap."""
    case = CASES["latch"]
    pdk = pdks.load("gf180mcuD")
    return case.place(Layout(case.block(pdk), pdk))


def _expanded(text: str) -> Expansion:
    return expand(parse(text), _rows(), name="test")


# q's contacts of both transistor rows on one run: the label above it names
# the PMOS row's, the one below the NMOS row's.
TWO_ROWS = """
vdd     [──────── vdd ────────]
pmos    [                     ]
          q.sd↓ ━━━━━━━━ q.sd↑
nmos    [                     ]
vss     [──────── vss ────────]
"""

# A column of vss rising from a landing in the middle of vss's rail.
MIDDLE = """
vdd     [────── vdd ───║────────]
pmos    [              ║        ]
nmos    [              ║        ]
vss     [────── vss ───•────────]
"""


# Two vdd tracks between two columns, which rise from landings on vdd's
# rail: each column joins its landing and its two tracks' vias.
TRACKS = """
          A          B
          •━━━━━━━━━━•
          ║          ║
          •━━━━━━━━━━•
          ║          ║
vdd     [─•── vdd ───•───]
pmos    [                ]
nmos    [                ]
vss     [──────── vss ───]
"""


class CollectorTest(unittest.TestCase):
    def test_a_collector_collects_one_rows_contacts(self) -> None:
        with self.assertRaisesRegex(
            PictureError,
            re.escape(
                "line 3, column 26: q.sd↑ names nmos's contacts, but the "
                "collector's first label, q.sd↓, names pmos's: a collector "
                "collects one row's contacts"
            ),
        ):
            _expanded(TWO_ROWS)
        # Each on its own run, they are two collectors.
        apart = TWO_ROWS.replace("━━━━━━━━ q.sd↑", "━━━•  •━ q.sd↑")
        names = [n.name for n in _expanded(apart).graph.nodes]
        for row in ("pmos", "nmos"):
            self.assertTrue(any(n.startswith(f"{row}.q.sd.collect") for n in names))


class LandingTest(unittest.TestCase):
    def test_a_landing_in_the_middle_of_a_rail_lands_once(self) -> None:
        expansion = _expanded(MIDDLE)
        landings = [
            n
            for n in expansion.graph.nodes
            if isinstance(n, core.Via) and n.name.startswith("vss.landing")
        ]
        self.assertEqual([n.name for n in landings], ["vss.landing"])
        self.assertIn(
            ((3, 23), "• landing on vss's rail (vss), m1 to m3"), expansion.notes
        )

    def test_beside_straps_it_stands_on_the_side_the_rail_is_drawn(self) -> None:
        strapped = MIDDLE.replace(
            "nmos    [              ║", "nmos    [ vss.sd↓      ║"
        )
        with self.assertRaisesRegex(
            PictureError,
            re.escape(
                "line 4, column 24: a landing in the middle of vss's rail, which "
                "other contacts are strapped to"
            ),
        ):
            _expanded(strapped)
        # The rail on one side, it stands beyond the straps on that side.
        right = strapped.replace("───•────────]", "───•        ]")
        orders = [o.name for o in _expanded(right).graph.orders]
        self.assertIn("vss.landing_beside_straps", orders)


class ColumnTest(unittest.TestCase):
    def test_two_vias_that_one_column_joins_have_no_order(self) -> None:
        # The column's wire puts one below the other, and joins their m3
        # pads, so the tracks are as close as their m2 lets them be: the
        # vias' m2 pads a spacing apart, not their wider m3 pads.
        pdk = pdks.load("gf180mcuD")
        case = CASES["latch"]
        layout = Layout(case.block(pdk), pdk)
        native = case.place(layout)
        expanded = expand(parse(TRACKS), native, name="test")
        joined = {
            frozenset(pair)
            for pair in (
                ("vdd.landing", "via.A.L3"),
                ("via.A.L3", "via.A.L1"),
                ("vdd.landing.2", "via.B.L3"),
                ("via.B.L3", "via.B.L1"),
            )
        }
        self.assertEqual(set(expanded.joined), joined)
        self.assertEqual(set(expanded.joined.values()), {"m3"})
        ordered = {frozenset(o.items) for o in expanded.graph.orders}
        self.assertFalse(ordered & joined)
        # The proof still covers every pair of shapes. Against the vdd tap
        # row, on its own layers, the lower track keeps only a grid, so its
        # via's cut and its m2 lack a proof against each landing's, which
        # draw() adds orders for: but not on m3, which the column joins.
        drawn = draw(layout, expanded, native)
        self.assertEqual(
            [(o.items, o.layers) for o in drawn.completed],
            [
                (("vdd.landing", "via.A.L3"), ("via2", "m2")),
                (("vdd.landing", "wire.L3.A-B"), ("m2",)),
                (("vdd.landing.2", "via.B.L3"), ("via2", "m2")),
                (("vdd.landing.2", "wire.L3.A-B"), ("m2",)),
            ],
        )
        at = {n: y for n, _, y in drawn.lowered.points}
        pads = {
            s.layer: s.rect.height
            for owner, s in drawn.lowered.shapes
            if owner == "via.A.L1"
        }
        pitch = pads["m2"] + layout.tech.space("m2")
        self.assertEqual(at["via.A.L1"] - at["via.A.L3"], pitch)
        self.assertLess(pitch, pads["m3"] + layout.tech.space("m3"))

    def test_draw_completes_an_order_between_them_off_the_columns_layer(
        self,
    ) -> None:
        # Where the proof lacks two such vias' cuts apart, the order that
        # draw() adds keeps apart their cuts and their pads around them, but
        # for those on the column's layer, which it joins.
        pdk = pdks.load("gf180mcuD")
        layout = Layout(CASES["latch"].block(pdk), pdk)
        self.assertEqual(expansions._completing(layout, "via2"), ("via2", "m2", "m3"))
        self.assertEqual(expansions._completing(layout, "via2", "m3"), ("via2", "m2"))
        self.assertEqual(expansions._completing(layout, "m2", "m3"), ("m2",))


if __name__ == "__main__":
    unittest.main()
