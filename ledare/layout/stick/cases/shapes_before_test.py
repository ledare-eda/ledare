"""The pads' sides near shapes drawn before the routing break their ties by
the keys of the native objects that hold those shapes, in their holders'
frames (`Places.shape`), as the graph's order breaks the solve's other ties
(decisions/routing.md, "The metric solve breaks its ties in the
graph's order"): never by the order in which the layout drew the shapes,
nor by where their rows stand, as the pictures' shapes_before_test.py
holds their fixtures. On some of Ledare's cases on Stick, those
with like shapes in different rows, and two frames: each drawn, then again
with those shapes in reverse as the lowering reads them, and, where its rows
leave a gap to the lowering, again in reverse at the gaps that the first
drawing derived, pinned, where the rows, and so the shapes, stand elsewhere
than where the first lowering read them: each the same cell. A shape that
no native object holds is keyed in the layout's frame, after every held
one, so its key moves with its row; the order, which breaks the ties,
doesn't.

Its cases are those of the pictures' list whose families are on Stick so
far, which are all of its families now. Its arguments give the
diagrams and Stick's programs (fixture_goldens.configured). Each is drawn
by the Python's drawing step (`Fixture.drawn_by_python`), whose snapshot
and first request it patches, until it becomes a test of the lowering's
crate, on its requests (proposals/layout_in_rust.md, "The tests of the
Python drawing's own state")."""

from __future__ import annotations

import sys
import unittest
from collections.abc import Iterator
from contextlib import contextmanager
from dataclasses import replace
from unittest import mock

from ledare.layout.layout import Layout, Snapshot
from ledare.layout.routing import lowered
from ledare.layout.routing.derived_gaps import (
    Gaps,
    compared,
    placed,
    stated,
    unlike,
)
from ledare.layout.routing.lowered import Run
from ledare.layout.routing.lowering.request import Request
from ledare.layout.routing.lowering.results import Decision, Drawn
from ledare.layout.stick.cases import fixture_goldens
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


@contextmanager
def first_gaps() -> Iterator[list[Gaps]]:
    """The gaps between the rows of the first lowering within it, as its
    first request, which the caller's side hands the program, holds them
    (`lowered.first`)."""
    found: list[Gaps] = []
    first = lowered.first

    def asked(request: Request, run: Run | None = None) -> Drawn | Decision:
        native = request.placed.native_rows
        if not found and native is not None:
            found.append(placed(native))
        return first(request, run)

    with mock.patch.object(lowered, "first", asked):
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
        with first_gaps() as gaps:
            derived = fixture.drawn_by_python(self.pdk)
        cells = derived.cell.library(self.pdk)
        with reversed_shapes():
            again = fixture.drawn_by_python(self.pdk).cell.library(self.pdk)
        self.assertEqual(
            again.SerializeToString(deterministic=True),
            cells.SerializeToString(deterministic=True),
            unlike(cells, again),
        )
        native = derived.native_rows
        assert native is not None
        if not native.any_free:
            return
        with reversed_shapes(), stated(placed(native)), first_gaps() as pinned_gaps:
            pinned = fixture.drawn_by_python(self.pdk)
        result = compared(derived, pinned, self.pdk)
        self.assertTrue(result.same_cells, f"at the gaps pinned: {result.unlike}")
        # The rows stand elsewhere at the derived gaps than where the first
        # lowering read them, so that the shapes drawn before the routing
        # stand elsewhere in the layout's frame too.
        (first,), (at_pinned,) = gaps, pinned_gaps
        self.assertNotEqual(replace(at_pinned, free=True), first)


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
    rest = fixture_goldens.configured(sys.argv[1:])
    sharded_unittest.main(argv=[sys.argv[0], *rest])
