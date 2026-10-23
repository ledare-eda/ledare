"""What the expansion refuses, draws once or leaves unordered, on the
latch's rows (crossing_cases.py): a collector whose labels name two rows, a
landing with the rail drawn on both sides of it, two vias that one column
joins, and an overlay's column on a collector's or an access's via, or
passing over a via that it doesn't join."""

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
    overlay,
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


# The PMOS row's q contact, collected above the row from both sides, or
# accessed above it; and its vdd contact's access beside q's.
COLLECTED = """
top
vdd     [──────── vdd ─────────]
          q.sd↑ ━━━━•━━━━ q.sd↑
pmos    [                      ]
nmos    [                      ]
vss     [──────── vss ─────────]
"""

ACCESSED = """
top
vdd     [──────── vdd ─────────]
          • q.sd↑   • vdd.sd↑
pmos    [                      ]
nmos    [                      ]
vss     [──────── vss ─────────]
"""

# A column from the top edge to COLLECTED's middle via, and one to
# ACCESSED's q via.
RISING = """
top                 ↑
                    ║
                    •
"""

RISING_AT_Q = """
top       ↑
          ║
          •
"""

# A run from ACCESSED's q via to the right edge, over vdd's via (on m1,
# first over q's label).
OVER = """
top

          •━━━━━━━━━━━━━━━━━━━━━━━━→
"""

# An m1 column from the top edge to ACCESSED's q via, across vdd's rail; and
# one to its vdd via, across the rail's name.
ACROSS_THE_RAIL = """
top       ↑
          │
          •
"""

ACROSS_ITS_NAME = """
top                 ↑
                    │
                    •
"""

# A run from COLLECTED's middle via to the right edge, along its track.
ALONG = """
top

                    •━━━━━━━━━━━━━━━→
"""

# The PMOS row's q contact joined to the NMOS row's on m2, round two bends;
# and a run from the left edge to the upper via, over the upper bend.
BENT = """
top
vdd     [──────── vdd ─────────]
            ┏━━━━━━━• q.sd↑
pmos    [   ┃                  ]
nmos    [   ┃                  ]
            ┗━━━━━━━• q.sd↓
vss     [──────── vss ─────────]
"""

OVER_THE_BEND = """
top

        ←━━━━━━━━━━━•
"""

# A column from the top edge to no metal below, between ACCESSED's labels.
TO_NOTHING = """
top               ↑
                  ║
                  •
"""


class OverlayTest(unittest.TestCase):
    """An overlay's via on a via below adds its layers there: the via that
    an overlay's column rises from rises to the column's layer."""

    def via(self, expansion: Expansion, name: str) -> core.Via:
        (via,) = [
            n
            for n in expansion.graph.nodes
            if isinstance(n, core.Via) and n.name == name
        ]
        return via

    def test_an_overlays_column_is_a_collectors_spine(self) -> None:
        expansion = _expanded_over(COLLECTED, RISING)
        via = self.via(expansion, "pmos.q.sd.collect.via0")
        self.assertEqual((via.bottom, via.top), ("m1", "m3"))
        self.assertIn(
            (
                (2, 20),
                "• spine of pmos.q.sd.collect, rising on m3 at contact 1 of 1 "
                "(x -0.80)",
            ),
            expansion.notes,
        )

    def test_an_access_rises_to_an_overlays_column(self) -> None:
        expansion = _expanded_over(ACCESSED, RISING_AT_Q)
        via = self.via(expansion, "pmos.q.sd.access.via")
        self.assertEqual((via.bottom, via.top), ("m1", "m3"))

    def test_an_overlays_run_passes_over_metal_of_other_layers_only(self) -> None:
        # On m4 the run passes over vdd's via, an m1 to m2 via; on m2 it
        # would short them. The cells are those of the picture below.
        expansion = _expanded_over(ACCESSED, OVER.replace("━", "┅"))
        self.assertEqual(self.via(expansion, "pmos.q.sd.access.via").top, "m4")
        refused = {
            "over a via's pad": (
                ACCESSED,
                OVER,
                "line 3, column 21 of the picture below: the overlay's m2 run "
                "passes over pmos.vdd.sd.access.via, a via from m1 to m2, "
                "without joining it, which would short them on m2",
            ),
            "over a label, whose contacts' straps are m1": (
                ACCESSED,
                OVER.replace("━", "─"),
                "line 3, column 13 of the picture below: the overlay's m1 run "
                "passes over q.sd↑, whose contacts and their straps are m1, "
                "without joining it",
            ),
            "over a rail": (
                ACCESSED,
                ACROSS_THE_RAIL,
                "line 2, column 11 of the picture below: the overlay's m1 run "
                "passes over vdd's rail without joining it",
            ),
            "over a rail's name": (
                ACCESSED,
                ACROSS_ITS_NAME,
                "line 2, column 21 of the picture below: the overlay's m1 run "
                "passes over vdd's rail without joining it",
            ),
            "over a run": (
                COLLECTED,
                ALONG,
                "line 3, column 22 of the picture below: the overlay's m2 run "
                "passes over an m2 run without joining it",
            ),
            "over a bend": (
                BENT,
                OVER_THE_BEND,
                "line 3, column 13 of the picture below: the overlay's m2 run "
                "passes over an m2 bend without joining it",
            ),
        }
        _expanded(BENT)
        for what, (text, top, message) in refused.items():
            with (
                self.subTest(what),
                self.assertRaisesRegex(PictureError, "^" + re.escape(message)),
            ):
                _expanded_over(text, top)

    def test_an_overlays_via_on_no_metal_with_one_layer_is_refused(self) -> None:
        # It joins nothing, as where the picture below is edited without the
        # overlay; said before the collector or access it was drawn for
        # would find no layer to rise to.
        with self.assertRaisesRegex(
            PictureError,
            re.escape(
                "line 3, column 19 of the picture below: the overlay's via has "
                "one layer, m3, and stands on no metal below, so it joins nothing"
            ),
        ):
            _expanded_over(ACCESSED, TO_NOTHING)


def _expanded_over(text: str, top: str) -> Expansion:
    return expand(overlay(parse(text), parse(top)), _rows(), name="test")


if __name__ == "__main__":
    unittest.main()
