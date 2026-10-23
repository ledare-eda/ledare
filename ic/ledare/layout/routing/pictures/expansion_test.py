"""What the expansion refuses or draws once, on the latch's rows
(crossing_cases.py): a collector whose labels name two rows, and a landing
with the rail drawn on both sides of it."""

from __future__ import annotations

import re
import unittest

from ic.ledare.layout.layout import Layout, NativeRows
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing.pictures import Expansion, PictureError, expand, parse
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


if __name__ == "__main__":
    unittest.main()
