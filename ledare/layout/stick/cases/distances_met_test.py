# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A distance that a drawing meets draws the same cell (decisions/routing.md,
"Two items of the graph are held at most a distance apart, across x or
across y, by the IR's own relation, ..."), on Ledare's cases on Stick whose
solve leaves rooms, orders and gaps open (`CASES`), each on the PDKs that it
draws on.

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
prove a pair apart where it needed an order: the landings' `between` takes
four fewer on sky130A, and on gf180mcuD three fewer and one on m2 alone
where it took it on via1, m1 and m2, and the frames' `top` two fewer and
three on fewer layers on sky130A and one fewer and one on fewer layers on
gf180mcuD, which the test holds (`PROVED_APART`), as a
drawing given no distances draws the cell that the test expects. No
diagram's word states a distance yet (proposals/done/stick_column_places.md,
step 4), so the test adds them to the graph of the `Expanded` that the
expansion writes, before the drawing program draws it (`Fixture.edited`,
`TestEdits.expanded`). Each case is drawn by the drawing program, what its
lowering drew read from what it wrote (`--drawn`, `DrawnLayout.lowered`).

It imports derived_gaps.py from ledare/layout/routing. Its arguments give the
diagrams, Stick's programs and the drawing program
(fixture_goldens.configured).
"""

from __future__ import annotations

import sys
import unittest
from collections.abc import Callable, Sequence

from ledare.layout.choices import Choices
from ledare.layout.drawers.diagram_edits import TestEdits
from ledare.layout.routing import graph_pb2
from ledare.layout.routing.derived_gaps import Drawing, compared, ways_taken
from ledare.layout.routing.graph import Distance, Graph
from ledare.layout.routing.graph_messages import graph_of_message
from ledare.layout.routing.lowering.results import Drawn
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.expansion import expansion_pb2
from third_party.python import sharded_unittest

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

# The orders that the distances prove apart, by case and PDK, as many as
# measured: those that the drawing no longer takes, and those that it takes
# on fewer layers; none for a case and PDK that isn't listed. These tell
# whether the drawing program drew with the distances, which the cells,
# ways, gaps and points, the same, don't.
PROVED_APART = {
    ("landings", "between", "sky130A"): (4, 0),
    ("landings", "between", "gf180mcuD"): (3, 1),
    ("frames", "top gaps=auto", "sky130A"): (2, 3),
    ("frames", "top gaps=auto", "gf180mcuD"): (1, 1),
}

# How much looser than where they stand the nearer pair is held: off the
# 5 nm grid, so that the bound, rounded down, is where they stand.
LOOSER = 3


def with_distances(
    added: Sequence[Distance],
) -> Callable[[expansion_pb2.Expanded], expansion_pb2.Expanded]:
    """The edit of an `Expanded` that adds ``added`` to its graph's
    distances, after its own, as a graph that held them would list them,
    each on its own axis."""

    def edited(expanded: expansion_pb2.Expanded) -> expansion_pb2.Expanded:
        expanded.graph.distances.extend(
            graph_pb2.Distance(
                name=d.name,
                first=d.first,
                second=d.second,
                most=d.most,
                label=d.label,
                across_y=d.across_y,
            )
            for d in added
        )
        return expanded

    return edited


def distances_met(graph: Graph, drawn: Drawn) -> tuple[Distance, ...]:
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


def orders_by_pair(
    lowered_choices: Sequence[Choices],
) -> dict[tuple[str, str, str], frozenset[str]]:
    """The orders that a layout's lowerings took, as they reported their
    choices, ``lowered_choices``, the forced and the stated among them
    (`OrderTaken`), by their two objects and their relation, each with the
    layers that it holds them apart on, empty for every layer, as `order`
    states them (statements.py's `Ordered`)."""
    found: dict[tuple[str, str, str], frozenset[str]] = {}
    for choices in lowered_choices:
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
                derived = fixture.drawn(pdk)
                first = [(graph_of_message(derived.expanded.graph), derived.lowered)]
                added = tuple(distances_met(g, d) for g, d in first)
                # The farther pair stands apart: a bound of 0 alone would
                # say nothing of whether a distance that binds draws the
                # same.
                self.assertTrue(any(d[0].most > 0 for d in added), added)
                (distances,) = added
                held = fixture.edited(
                    pdk, TestEdits(expanded=with_distances(distances))
                )
                again = [(graph_of_message(held.expanded.graph), held.lowered)]
                self.assertEqual(
                    [g.distances[-2:] for g, _ in again], [tuple(d) for d in added]
                )
                result = compared(
                    Drawing.of_program(derived), Drawing.of_program(held), pdk
                )
                self.assertTrue(result.same_cells, result.unlike)
                self.assertEqual(result.stated_gaps, result.derived_gaps)
                derived_choices = (derived.lowered.choices,)
                held_choices = (held.lowered.choices,)
                self.assertEqual(ways_taken(held_choices), ways_taken(derived_choices))
                # Each order that it took is one that it took without the
                # distances, of the same pair and relation, on the same
                # layers or some of them: the distances' differences may
                # prove a pair apart on a layer, or on all, where it needed
                # an order, as rows held where the solve stood them do
                # (derived_gaps.py's `Compared.same_orders`), and leave the
                # cell as it was.
                taken = orders_by_pair(held_choices)
                derived_taken = orders_by_pair(derived_choices)
                for pair, layers in taken.items():
                    self.assertIn(pair, derived_taken)
                    every = derived_taken[pair]
                    # No layers is every layer.
                    self.assertTrue(
                        not every or (layers and layers <= every), (pair, layers, every)
                    )
                self.assertEqual(
                    (
                        len(derived_taken.keys() - taken.keys()),
                        sum(layers != derived_taken[p] for p, layers in taken.items()),
                    ),
                    PROVED_APART.get((self.family, self.name, pdk), (0, 0)),
                    "orders that the distances prove apart: dropped, narrowed",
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
