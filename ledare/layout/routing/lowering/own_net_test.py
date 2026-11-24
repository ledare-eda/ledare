"""The separation proof between a routed shape and a shape drawn before the
routing of its own net (decisions/routing.md, "The lowering fills
the gap between two shapes of one net ..."), through a layout: a fill
beside a native piece carries its joints no further than the shapes that it
joins, so the proof lacks what stands beyond them. The joints, the proof's
lacks and fills of one conductor, and the order completion's and a via's
larger pads' treatment of metal of the net that isn't one conductor with the
routing, are held by the crates' tests (proofs_tests.rs,
realization_tests.rs, open_orders_tests.rs, via_rows_tests.rs)."""

from __future__ import annotations

import unittest

from ledare import units
from ledare.layout import cell_pb2
from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout
from ledare.layout.routing.graph import (
    Graph,
    Junction,
    Pin,
    Segment,
)
from ledare.layout.routing.lowered import apply_lowering
from ledare.layout.routing.lowering import Lack, Object, Unproven
from ledare.layout.routing.lowering.failures import Unfilled
from ledare.layout.routing.orders import bottom_to_top
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdks
from ledare.schematic.schematic import Netlist, ground, inout

_PDK = pdks.load("gf180mcuD")
_TECH = Tech(_PDK)
# m1's least space and width on gf180mcuD, and its grid.
SPACE, WIDTH, GRID = _TECH.space("m1"), _TECH.width("m1"), _TECH.grid
NET = "n"


def _layout() -> Layout:
    """A layout of a block of net ``NET``, nothing drawn."""
    nets = Netlist()
    resistor = _PDK.resistor_class("poly_high").resistor(l=units.um(6))
    nets.add("R0", resistor, a=NET, b="m", body="vss")
    block = nets.build("own_net", [inout(NET), inout("m"), ground("vss")])
    return Layout(block, _PDK)


class ProofTest(unittest.TestCase):
    def test_a_fill_beside_the_piece_carries_its_joints_no_further(self) -> None:
        # Pin a on A2, n's m1, from which f rises to n and g runs left, past
        # A2's end, a grid step under m1's space above it: g is one with A2
        # through n, f's other end, and the gap between them is filled. h
        # falls from g's end at m beside A2's end, as near, to pin c on
        # another piece of n. The fill joins what g joins, m among it, but
        # h, which stands at m, is no more one with A2 for that: the proof,
        # the fills and the candidates read the joints of the routing's own
        # shapes, before any fill, and the proof lacks h's separation, where
        # it once read the fill's and let `finish` find the gap; and the gap
        # between h and the fill, which nothing fills.
        gap = SPACE - GRID
        layout = _layout()
        piece = Rect(0, 0, 4000, 400)
        layout.cell.add("m1", piece, NET, cell_pb2.Shape.BLOCK)
        layout.cell.add(
            "m1",
            Rect(-gap - WIDTH - 1000, -3000, -gap, -1500),
            NET,
            cell_pb2.Shape.BLOCK,
        )
        graph = Graph(
            (Pin("a", "a"), Pin("c", "c"), Junction("n", "m1"), Junction("m", "m1")),
            (
                Segment("f", "m1", "a", "n", "up"),
                Segment("g", "m1", "n", "m", "left"),
                Segment("h", "m1", "m", "c", "down"),
            ),
            # g as low as the floor lets it, its drawn space above.
            (bottom_to_top(["floor", "g"]),),
        )
        pins = {
            "a": Shape("m1", Rect(3600, 0, 3600 + WIDTH, 400), NET),
            "c": Shape("m1", Rect(-gap - WIDTH, -2000, -gap, -1500), NET),
        }
        floor = Rect(1000, -5000, 2000, piece.y1 + gap - _TECH.drawn_space("m1"))
        with self.assertRaises(Unproven) as raised:
            apply_lowering(layout, graph, pins, {"floor": Object(floor)})
        # h faces the fill at the same gap as A2: that fill cannot be
        # filled in turn. Its height is that gap too, narrower than WIDTH.
        self.assertEqual(
            raised.exception.lacking,
            Unfilled(
                "h", NET, "$native_fill:g:0", NET, "m1", gap, SPACE, True, gap, WIDTH
            ),
        )
        self.assertEqual(
            raised.exception.lacks,
            (
                Lack("h", "m1", "g", "m1", second_fill="$native_fill:g:0"),
                Lack("h", "m1", "existing geometry", "m1"),
            ),
        )


if __name__ == "__main__":
    unittest.main()
