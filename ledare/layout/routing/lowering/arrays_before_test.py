"""The arrays' rule between the lowering's vias and the cuts drawn before
the routing (decisions/routing.md, "Where the lowering's cuts
make a cluster ..."), on cuts of Ledare's own: a lowering beside an array
drawn before, whose order with it keeps the gap, stands its via at the
array's space, where it stood within the decks' reach under it. The
selection, its gap, the proof, the order completion's candidates and a
via's larger ways are held by the crates' tests (array_rule_tests.rs,
proofs_tests.rs, via_choices_tests.rs, assembly_tests.rs)."""

from __future__ import annotations

import unittest

from ledare import units
from ledare.layout import cell_pb2
from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, no_end_pads
from ledare.layout.routing.graph import Graph, Junction, Pin, Segment, Via
from ledare.layout.routing.lowered import apply_lowering
from ledare.layout.routing.lowering import Object
from ledare.layout.routing.orders import left_to_right
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdks
from ledare.schematic.schematic import Netlist, ground, inout

_PDK = pdks.load("gf180mcuD")
_TECH = Tech(_PDK)
_CUT = _TECH.cut("via1")
# via1's cut and the array's space on gf180mcuD: 0.26 and 0.36 um.
SIZE = _CUT.size_nm
ARRAY = _CUT.array_space_nm
NET = "n"


def _grid(x: int, y: int, columns: int, rows: int, space: int) -> list[Shape]:
    """``columns`` x ``rows`` via1 cuts of ``NET``, ``space`` apart, from
    (x, y)."""
    return [
        Shape("via1", Rect(x0, y0, x0 + SIZE, y0 + SIZE), NET)
        for i in range(columns)
        for j in range(rows)
        for x0, y0 in ((x + i * (SIZE + space), y + j * (SIZE + space)),)
    ]


# A 4 x 4 array of via1 drawn before the routing, at the array's space,
# 2.12 um across from the origin.
ARRAY_CUTS = _grid(0, 0, 4, 4, ARRAY)
EDGE = 4 * SIZE + 3 * ARRAY


def _layout() -> Layout:
    """A layout of a block of net ``NET``, nothing drawn."""
    nets = Netlist()
    resistor = _PDK.resistor_class("poly_high").resistor(l=units.um(6))
    nets.add("R0", resistor, a=NET, b="m", body="vss")
    block = nets.build("arrays_before", [inout(NET), inout("m"), ground("vss")])
    return Layout(block, _PDK)


class LoweringTest(unittest.TestCase):
    def test_a_via_ordered_beside_an_array_drawn_before_keeps_its_space(
        self,
    ) -> None:
        # A 4 x 4 array of n's via1 drawn before the routing, its m2 pad and
        # its cuts a placed object, arr, of both layers, and v at pin a on
        # n's m1 right of it, which an order keeps right of arr. The order
        # kept the m2 pads' space, so v's cut stood 0.35 um from the array's,
        # within the decks' reach under the array's space; it keeps the
        # array's space from arr. An object of m2 alone holds none of the
        # cuts (graph_order.rs's `holder`), so that no order could keep v's
        # cut from them, and the proof would lack them.
        layout = _layout()
        # The order keeps v's pads, not the room of their end pads, which an
        # object of its own net's metal would keep off too, from arr
        # (decisions/routing.md, "The lowering keeps the room of
        # the end pad ...").
        layout.state(no_end_pads(why="the test's subject is the cuts' space"))
        for shape in ARRAY_CUTS:
            layout.cell.add(shape.layer, shape.rect, NET, cell_pb2.Shape.BLOCK)
        box = Rect(0, 0, EDGE, EDGE)
        pad = Rect(box.x0 - 10, box.y0 - 60, box.x1 + 10, box.y1 + 60)
        layout.cell.add("m2", pad, NET, cell_pb2.Shape.BLOCK)
        x = box.x1 + 350
        layout.cell.add(
            "m1",
            Rect(box.x0 - 60, box.y0 - 60, x + SIZE + 460, box.y1 + 60),
            NET,
            cell_pb2.Shape.BLOCK,
        )
        pin = Shape("m1", Rect(x, box.y0, x + SIZE + 400, box.y0 + SIZE + 120), NET)
        graph = Graph(
            (Pin("a", "a"), Via("v", "m1", "m2", at="a"), Junction("j", "m2")),
            (Segment("s", "m2", "v", "j", "right"),),
            (left_to_right(["arr", "v"]),),
        )
        objects = {"arr": Object(pad, ("m2", "via1"))}
        drawn = apply_lowering(layout, graph, {"a": pin}, objects)
        (cut,) = (s.rect for _, s in drawn.shapes if s.layer == "via1")
        self.assertEqual(cut.x0 - pad.x1, ARRAY)


if __name__ == "__main__":
    unittest.main()
