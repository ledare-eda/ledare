"""A distance that a drawing meets draws the same cell (decisions/routing.md,
"Two items of the graph are held at most a distance apart across x by the
IR's own relation, ..."), on Ledare's cases on Stick whose solve leaves
rooms, orders and gaps open (`CASES`), each on the PDKs that it draws on.

Each case is drawn, then again with two distances added to each graph that
it lowers, of pairs of its columns measured on the first drawing: its first
vertical segment and the one that stands farthest from it across x, held at
most as far apart as they stand, and the first and the nearest other, held
at most `LOOSER` nm further, which the grid rounds down to where they stand.
The best of a set is the best of any part of it that holds it, so each is
drawn the same: its cell byte for byte, the ways of its vias' cuts, the
gaps where it stood its rows, and every node's point; and each order that
it took is one that it took without the distances, of the same pair and
relation, on its layers or some of them, as the distances' differences may
prove a pair apart where it needed an order (the landings' `between` takes
four fewer on sky130A, and on gf180mcuD one on m2 alone where it took it on
via1, m1 and m2). No diagram's word states a distance yet (proposals/done/stick_column_places.md,
step 4), so the test adds them to the graph that the expansion gives, where
`lowered.lower` takes it.

It imports derived_gaps.py from ledare/layout/routing. Its arguments give the
diagrams and Stick's programs (fixture_goldens.configured).
"""

from __future__ import annotations

import sys
import unittest
from collections.abc import Iterator, Sequence
from contextlib import contextmanager
from dataclasses import replace
from typing import Any
from unittest import mock

from ledare.layout.layout import Layout
from ledare.layout.routing import lowered
from ledare.layout.routing.derived_gaps import (
    compared,
    ways_taken,
)
from ledare.layout.routing.graph import Distance, Graph
from ledare.layout.routing.lowered import DrawnGraph
from ledare.layout.stick.cases import fixture_goldens
from tools.python import sharded_unittest

# The cases, by family and name, whose solve leaves choices open: rooms of
# their vias' cuts, open orders and, but the landings' track and the
# crossings' latch, a free gap between their rows; the latch's rooms
# include a group of several vias at one cut's room.
CASES = (
    ("crossings", "latch"),
    ("frames", "top gaps=auto"),
    ("frames", "level gaps=auto"),
    ("landings", "between"),
    ("landings", "beyond"),
    ("landings", "track"),
    ("resistors", "pair"),
    ("resistors", "between"),
)

# How much looser than where they stand the nearer pair is held: off the
# 5 nm grid, so that the bound, rounded down, is where they stand.
LOOSER = 3


@contextmanager
def lowered_graphs(
    added: Sequence[tuple[Distance, ...]] = (),
) -> Iterator[list[tuple[Graph, DrawnGraph]]]:
    """Each graph that `lowered.lower` lowers within it, in the order
    lowered, with what it drew; with ``added``, the graph of the ``i``th
    lowering with ``added[i]``'s distances added to it before it lowers."""
    found: list[tuple[Graph, DrawnGraph]] = []
    lower = lowered.lower

    def lowering(*args: Any, **kwargs: Any) -> DrawnGraph:
        snapshot, graph, *rest = args
        i = len(found)
        if i < len(added):
            graph = replace(graph, distances=graph.distances + added[i])
        drawn = lower(snapshot, graph, *rest, **kwargs)
        found.append((graph, drawn))
        return drawn

    with mock.patch.object(lowered, "lower", lowering):
        yield found


def distances_met(graph: Graph, drawn: DrawnGraph) -> tuple[Distance, ...]:
    """Two distances that ``drawn`` meets, of ``graph``'s vertical segments
    by the x of their start's point as drawn: the first's and the farthest
    other's, at most as far apart as they stand, and the first's and the
    nearest other's, at most `LOOSER` nm further."""
    x = {name: at for name, at, _ in drawn.points}
    columns = [
        (s.name, x[s.start]) for s in graph.segments if s.direction in ("up", "down")
    ]
    assert len(columns) >= 2, f"{len(columns)} columns"
    (first, at), others = columns[0], columns[1:]
    far = max(others, key=lambda c: abs(c[1] - at))
    near = min(others, key=lambda c: abs(c[1] - at))
    return (
        Distance("met.far", first, far[0], abs(far[1] - at)),
        Distance("met.near", first, near[0], abs(near[1] - at) + LOOSER),
    )


def orders_by_pair(layout: Layout) -> dict[tuple[str, str, str], frozenset[str]]:
    """The orders that ``layout``'s lowerings took, the forced and the
    stated among them (`OrderTaken`), by their two objects and their
    relation, each with the layers that it holds them apart on, empty for
    every layer, as `order` states them (statements.py's `Ordered`)."""
    found: dict[tuple[str, str, str], frozenset[str]] = {}
    for choices in layout.lowered_choices:
        for taken in choices.orders:
            o = taken.order
            found[o.first, o.second, o.relation] = frozenset(o.layers)
    return found


class DistancesMetTest(unittest.TestCase):
    family: str
    name: str

    def test_a_distance_that_the_drawing_meets_draws_the_same(self) -> None:
        fixture = next(
            f for f in fixture_goldens.fixtures(self.family) if f.name == self.name
        )
        drawn = 0
        for pdk in fixture_goldens.PDKS:
            if pdk not in fixture.pdks:
                continue
            drawn += 1
            with self.subTest(pdk=pdk):
                with lowered_graphs() as first:
                    derived = fixture.drawn(pdk)
                added = tuple(distances_met(g, d) for g, d in first)
                # The farther pair stands apart: a bound of 0 alone would
                # say nothing of whether a distance that binds draws the
                # same.
                self.assertTrue(any(d[0].most > 0 for d in added), added)
                with lowered_graphs(added) as again:
                    held = fixture.drawn(pdk)
                self.assertEqual(
                    [g.distances[-2:] for g, _ in again], [tuple(d) for d in added]
                )
                result = compared(derived, held, pdk)
                self.assertTrue(result.same_cells, result.unlike)
                self.assertEqual(result.stated_gaps, result.derived_gaps)
                self.assertEqual(
                    ways_taken(held.lowered_choices),
                    ways_taken(derived.lowered_choices),
                )
                # Each order that it took is one that it took without the
                # distances, of the same pair and relation, on the same
                # layers or some of them: the distances' differences may
                # prove a pair apart on a layer, or on all, where it needed
                # an order, as rows held where the solve stood them do
                # (derived_gaps.py's `Compared.same_orders`), and leave the
                # cell as it was.
                taken, derived_taken = orders_by_pair(held), orders_by_pair(derived)
                for pair, layers in taken.items():
                    self.assertIn(pair, derived_taken)
                    every = derived_taken[pair]
                    # No layers is every layer.
                    self.assertTrue(
                        not every or (layers and layers <= every), (pair, layers, every)
                    )
                self.assertEqual(
                    [d.points for _, d in again], [d.points for _, d in first]
                )
        self.assertGreater(drawn, 0)


for _family, _name in CASES:
    _class = f"DistancesMet_{_family}_{_name}"
    assert _class not in globals(), f"{_class} is listed twice"
    globals()[_class] = type(
        _class, (DistancesMetTest,), {"family": _family, "name": _name}
    )
del DistancesMetTest

if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    sharded_unittest.main(argv=[sys.argv[0], *rest])
