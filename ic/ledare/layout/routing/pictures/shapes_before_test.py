"""The pads' sides near shapes drawn before the routing break their ties by
the keys of the native objects that hold those shapes, in their holders'
frames (`Places.shape`), as the graph's order breaks the solve's other ties
(decisions/authored_routing.md, "The metric solve breaks its ties in the
graph's order"): never by the order in which the layout drew the shapes,
nor by where their rows stand. On some of Ledare's picture fixtures, those
with like shapes in different rows, and two frames: each drawn, then again
with those shapes in reverse as the lowering reads them, and, where its rows
leave a gap to the lowering, again in reverse at the gaps that the first
drawing derived, pinned, each the same cell; and those shapes on the
routing's layers, the cuts' and the layers that they join, in the order of
their keys as the first lowering reads them, the same at the rows' first
places as at the derived gaps pinned, each shape named by its rectangle in
its row's frame, and the keys of those that a native object holds the same.
A shape that no native object holds is keyed in the layout's frame, after
every held one, so its key moves with its row; the order, which breaks the
ties, doesn't."""

from __future__ import annotations

import unittest
from collections.abc import Iterator
from contextlib import contextmanager
from dataclasses import dataclass, replace
from unittest import mock

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.layout import Layout, Snapshot
from ic.ledare.layout.routing.graph import Graph
from ic.ledare.layout.routing.lowering import graph_order, placing
from ic.ledare.layout.routing.lowering.request import Request
from ic.ledare.layout.routing.pictures import fixture_goldens
from ic.ledare.layout.routing.pictures.derived_gaps import (
    Gaps,
    compared,
    placed,
    stated,
    unlike,
)
from ic.ledare.layout.tech import Tech
from tools.python import sharded_unittest

# Each case: a fixture's family and name, and a PDK.
CASES = (
    ("crossings", "latch_below_resets", "gf180mcuD"),
    ("crossings", "latch_below_resets", "sky130A"),
    ("crossings", "quad", "sky130A"),
    ("frames", "top gaps=auto", "gf180mcuD"),
    ("frames", "bottom gaps=at_least_2500_1000", "sky130A"),
)


@contextmanager
def reversed_shapes() -> Iterator[None]:
    """Each snapshot that a lowering reads with the shapes drawn before the
    routing in reverse."""
    snapshot = Layout.snapshot

    def reversing(layout: Layout) -> Snapshot:
        taken = snapshot(layout)
        return replace(taken, shapes=tuple(reversed(taken.shapes)))

    with mock.patch.object(Layout, "snapshot", reversing):
        yield


# A shape drawn before the routing, by its layer, its net, its row's name
# and its rectangle in its row's frame, wherever its row stands.
Named = tuple[str, str, str, tuple[int, int, int, int]]


@dataclass(frozen=True)
class Read:
    """What the first lowering of a drawing reads of the shapes drawn before
    the routing on the routing's layers: the gaps between its rows; the
    shapes in the order of their keys (`Places.shape`); and the keys of
    those that a native object holds, sorted."""

    gaps: Gaps
    in_order: list[Named]
    held: list[tuple[object, ...]]


@contextmanager
def first_keys() -> Iterator[list[Read]]:
    """What the first lowering drawn within it reads (`Read`)."""
    found: list[Read] = []
    places = graph_order.places

    def keying(request: Request, graph: Graph, *, tech: Tech) -> graph_order.Places:
        made = places(request, graph, tech=tech)
        native = request.placed.native_rows
        if not found and native is not None:
            frames = {f.name: f.envelope.x0 for f in native.frames}
            at = {
                r.declaration.name: (frames.get(r.frame, 0), r.offset)
                for r in native.rows
            }

            def named(s: Shape) -> Named:
                row = native.owners.get(s, "")
                dx, dy = at.get(row, (0, 0))
                r = s.rect
                return (
                    s.layer,
                    s.net,
                    row,
                    (r.x0 - dx, r.y0 - dy, r.x1 - dx, r.y1 - dy),
                )

            keyed = sorted(
                (
                    made.shape(placing.fixed(holder, s), s),
                    named(s),
                    holder in made.native,
                )
                for s in request.placed.shapes
                if s.layer in made.layers
                for holder in [graph_order.holder(native.objects, s.rect, made)]
            )
            found.append(
                Read(
                    placed(native),
                    [n for _, n, _ in keyed],
                    [k for k, _, held in keyed if held],
                )
            )
        return made

    with mock.patch.object(graph_order, "places", keying):
        yield found


class ShapesBeforeTest(unittest.TestCase):
    """A case's fixture drawn as the layout draws it, and again with the
    shapes drawn before the routing in reverse."""

    family: str
    name: str
    pdk: str

    def test_the_shapes_in_reverse_draw_the_same_cell(self) -> None:
        fixture = next(
            f for f in fixture_goldens.fixtures(self.family) if f.name == self.name
        )
        with first_keys() as keys:
            derived = fixture.drawn(self.pdk)
        cells = derived.cell.library(self.pdk)
        with reversed_shapes():
            again = fixture.drawn(self.pdk).cell.library(self.pdk)
        self.assertEqual(
            again.SerializeToString(deterministic=True),
            cells.SerializeToString(deterministic=True),
            unlike(cells, again),
        )
        native = derived.native_rows
        assert native is not None
        if not native.any_free:
            return
        with reversed_shapes(), stated(placed(native)), first_keys() as pinned_keys:
            pinned = fixture.drawn(self.pdk)
        result = compared(derived, pinned, self.pdk)
        self.assertTrue(result.same_cells, f"at the gaps pinned: {result.unlike}")
        # The rows stand elsewhere at the derived gaps than where the first
        # lowering read them, but each shape in its holder's frame where it
        # was.
        (first,), (at_pinned,) = keys, pinned_keys
        self.assertNotEqual(replace(at_pinned.gaps, free=True), first.gaps)
        self.assertEqual(at_pinned.in_order, first.in_order)
        self.assertTrue(first.held)
        self.assertEqual(at_pinned.held, first.held)


for _family, _name, _pdk in CASES:
    _class = "ShapesBefore_" + "_".join(
        "".join(c if c.isalnum() else "_" for c in part)
        for part in (_family, _name, _pdk)
    )
    globals()[_class] = type(
        _class,
        (ShapesBeforeTest,),
        {"family": _family, "name": _name, "pdk": _pdk},
    )
del ShapesBeforeTest

if __name__ == "__main__":
    sharded_unittest.main()
