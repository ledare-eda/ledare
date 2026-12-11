# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The pins of a lowering's report (pins.py's `pinning`), on reports written
by hand, by lowering.md's table ("The lowering's choices and their
statements"): each room that no statement gave (`RoomTaken.stated`, not its
mode), a statement of its own in the report's order, two cuts along its way
or one cut on its vias' nets for the reason given; each open order that no
statement gave; each side, which the report gives only where the solve chose
it; each gap pinned at its nm, by its frame. That they draw the same shapes stated back
is the drawing's lowering cases' (draw/lowering_cases' stated_tests.rs, and
routing/lowering's cases_test for the sides)."""

from __future__ import annotations

import unittest

from ledare.layout.choices import (
    Choices,
    FrameGapTaken,
    GapTaken,
    OrderTaken,
    RoomMode,
    RoomTaken,
    RoomVia,
    SideTaken,
)
from ledare.layout.errors import LayoutError
from ledare.layout.routing import graph_pb2
from ledare.layout.routing.pins import Pins, pinning
from ledare.layout.rows.native import at_least, auto
from ledare.layout.statements import side, single_cuts, two_cuts
from ledare.layout.techniques import Ordered

WHY = "the solve's choice"


def _room(
    choice: str,
    vias: tuple[tuple[str, str], ...],
    way: str,
    mode: RoomMode = "auto",
    stated: bool = False,
) -> RoomTaken:
    """The room of ``choice``, its vias each (name, net) with one cut,
    via1, taken ``way`` in ``mode``, its group its own, a statement giving
    it where ``stated``."""
    return RoomTaken(
        choice,
        tuple(RoomVia(v, net, frozenset({"via1"})) for v, net in vias),
        way,
        mode,
        choice,
        stated,
    )


class PinningTest(unittest.TestCase):
    def test_each_room_that_no_statement_gave_is_its_own_statement_in_order(
        self,
    ) -> None:
        # b's room along y before a's along x, then c's of one cut, whose
        # vias are on two nets, q's via first in the report: each its own
        # statement, at all its vias, in the report's order. Statements by
        # axis would put a's first, x before y; a room's first via alone
        # would give two_cuts("a1", ...); c's first via's net alone would
        # give ("q",), every room's nets ("m", "n", "p", "q"). d's room along
        # x and e's of one cut, each that a statement gave, are none of
        # them, which a pinning of every room would name twice, refused by
        # the layout's own statements of them. f's room along x has one way
        # left to it with no statement, as a drawing request's decision may
        # offer it: pinned, where a pinning that took its mode for a
        # statement would leave it to none.
        choices = Choices(
            rooms=(
                _room("b", (("b", "n"),), "y", "heuristic"),
                _room("a", (("a1", "n"), ("a2", "m")), "x"),
                _room("d", (("d", "n"),), "x", "stated", stated=True),
                _room("c", (("c2", "q"), ("c1", "p")), "one"),
                _room("e", (("e", "r"),), "one", "stated", stated=True),
                _room("f", (("f", "r"),), "x", "stated"),
            )
        )
        self.assertEqual(
            pinning(choices, why=WHY).rooms,
            (
                two_cuts("b", along="y"),
                two_cuts(("a1", "a2"), along="x"),
                single_cuts(("p", "q"), at=("c1", "c2"), why=WHY),
                two_cuts("f", along="x"),
            ),
        )

    def test_a_room_of_one_cut_gives_its_reason_and_refuses_none(self) -> None:
        # The reason given is the statement's, which the cell records; one
        # cut's room without a reason is refused as `single_cuts` refuses it.
        choices = Choices(rooms=(_room("c", (("c", "p"),), "one"),))
        (statement,) = pinning(choices, why="space between the rows").rooms
        self.assertEqual(
            statement, single_cuts("p", at="c", why="space between the rows")
        )
        with self.assertRaisesRegex(
            LayoutError, r"say why the nets keep single cuts \(why=\.\.\.\)"
        ):
            pinning(choices, why="")
        # Rooms of two cuts need no reason.
        two = Choices(rooms=(_room("a", (("a", "p"),), "x"),))
        self.assertEqual(pinning(two, why="").rooms, (two_cuts("a", along="x"),))

    def test_each_open_order_that_no_statement_gave_is_stated_in_order(
        self,
    ) -> None:
        # Of the four kinds of order, the open one that no statement gave
        # alone, each in the report's order: a forced one is no choice, and
        # a stated one the layout's. `open` alone would take q3, `not
        # stated` alone q2, and either of them both, q5 after q1.
        q1 = Ordered("p", "q1", "left of", ("m2",))
        q2 = Ordered("p", "q2", "below")
        q3 = Ordered("p", "q3", "above")
        q4 = Ordered("p", "q4", "right of")
        q5 = Ordered("q5", "p", "left of")
        choices = Choices(
            orders=(
                OrderTaken(q1, open=True, stated=False),
                OrderTaken(q2, open=False, stated=False),
                OrderTaken(q3, open=True, stated=True),
                OrderTaken(q4, open=False, stated=True),
                OrderTaken(q5, open=True, stated=False),
            )
        )
        self.assertEqual(pinning(choices, why=WHY).orders, (q1, q5))

    def test_each_gap_is_pinned_at_its_nm_by_its_frame(self) -> None:
        # Frame f's two gaps, at least 200 drawn 300 and pinned 500 drawn
        # 500, and g's one, auto drawn 700; between the frames, at least 0
        # drawn 900 and pinned 1200 drawn 1200. Each pinned at its nm, by
        # its frame in its order: the statements' values would give 200 for
        # 300 and auto for 700, gaps of every frame in one list would put
        # 700 among f's, and the pinned ones left out would drop 500 and
        # 1200.
        choices = Choices(
            gaps=(
                GapTaken("a", "b", "f", 300, at_least(200)),
                GapTaken("b", "c", "f", 500, 500),
                GapTaken("d", "e", "g", 700, auto),
            ),
            frame_gaps=(
                FrameGapTaken("f", "g", 900, at_least(0)),
                FrameGapTaken("g", "h", 1200, 1200),
            ),
        )
        pins = pinning(choices, why=WHY)
        self.assertEqual(dict(pins.gaps), {"f": (300, 500), "g": (700,)})
        self.assertEqual(pins.frame_gaps, (900, 1200))
        # One frame, as `place_rows` places it, by "".
        rows = Choices(
            gaps=(
                GapTaken("upper", "lower", "", 2500, auto),
                GapTaken("lower", "vss", "", 0, 0),
            )
        )
        self.assertEqual(dict(pinning(rows, why=WHY).gaps), {"": (2500, 0)})

    def test_each_side_is_its_statement_in_the_reports_order(self) -> None:
        # Two sides of v's pads, on m2 below w and on via1 right of u, one
        # of u's, and two of v's on m1 of two shapes drawn before the
        # routing that no object holds, by their places: each `side` of its
        # via, its item, its relation, its layer and its shape's place, in
        # the report's order. Every side reported is one that the solve
        # chose, as a stated side leaves no choice to report, so each is
        # pinned. A pinning that swapped the via and the item, took the
        # relation of the report's first side for all, or left the place
        # out, would state others.
        choices = Choices(
            sides=(
                SideTaken("v", "m2", "w", "below"),
                SideTaken("v", "via1", "u", "right of"),
                SideTaken("u", "via1", "v", "left of"),
                SideTaken("v", "m1", "existing geometry", "above", 0),
                SideTaken("v", "m1", "existing geometry", "below", 1),
            )
        )
        self.assertEqual(
            pinning(choices, why=WHY).sides,
            (
                side("v", "w", "below", layer="m2"),
                side("v", "u", "right of", layer="via1"),
                side("u", "v", "left of", layer="via1"),
                side("v", "existing geometry", "above", layer="m1", shape=0),
                side("v", "existing geometry", "below", layer="m1", shape=1),
            ),
        )

    def test_its_statements_are_its_rooms_then_its_orders_then_its_sides(
        self,
    ) -> None:
        # What `Layout.state` takes: the rooms' statements, then the orders',
        # then the sides'.
        order = Ordered("p", "q", "left of")
        choices = Choices(
            rooms=(_room("a", (("a", "n"),), "y"),),
            orders=(OrderTaken(order, open=True, stated=False),),
            sides=(SideTaken("a", "m2", "w", "above"),),
        )
        self.assertEqual(
            pinning(choices, why=WHY).statements,
            (two_cuts("a", along="y"), order, side("a", "w", "above", layer="m2")),
        )
        # Nothing reported, nothing pinned.
        self.assertEqual(pinning(Choices(), why=WHY), Pins())

    def test_an_item_of_a_chosen_alternatives_own_is_left_to_the_lowering(
        self,
    ) -> None:
        # The site s's alternative alt, which the lowering chose, owns a via
        # named "landing", of no prefix, and a segment "esc"; s's other
        # alternative, "other", owns "spare"; the graph's own via
        # "s.alt.base" starts as alt's items' names would. A room, an order
        # and a side of each: those that name "landing" or "esc" are left to
        # the lowering, those of "s.alt.base" and "spare" pinned. A rule by
        # names, "s.alt." first, would pin "landing", whose statement the
        # layout refuses, and leave out "s.alt.base".
        alt = graph_pb2.Alternative(
            name="alt",
            nodes=[graph_pb2.Node(via=graph_pb2.Via(name="landing"))],
            segments=[graph_pb2.Segment(name="esc")],
        )
        other = graph_pb2.Alternative(
            name="other",
            nodes=[graph_pb2.Node(via=graph_pb2.Via(name="spare"))],
        )
        sites = (graph_pb2.Site(name="s", alternatives=[alt, other]),)
        base = Ordered("s.alt.base", "w", "left of")
        own = Ordered("landing", "w", "left of")
        segment = Ordered("esc", "w", "below")
        choices = Choices(
            rooms=(
                _room("a", (("landing", "n"),), "x"),
                _room("b", (("s.alt.base", "n"),), "x"),
                _room("c", (("spare", "n"),), "y"),
            ),
            orders=(
                OrderTaken(own, open=True, stated=False),
                OrderTaken(segment, open=True, stated=False),
                OrderTaken(base, open=True, stated=False),
            ),
            sides=(
                SideTaken("landing", "m2", "w", "below"),
                SideTaken("s.alt.base", "m2", "w", "below"),
            ),
            sites=(("s", "alt"),),
        )
        pins = pinning(choices, why=WHY, sites=sites)
        self.assertEqual(
            pins.rooms,
            (two_cuts("s.alt.base", along="x"), two_cuts("spare", along="y")),
        )
        self.assertEqual(pins.orders, (base,))
        self.assertEqual(pins.sides, (side("s.alt.base", "w", "below", layer="m2"),))
        # A chosen site that the graph's sites lack can't be told apart.
        with self.assertRaisesRegex(ValueError, "don't offer"):
            pinning(choices, why=WHY)


if __name__ == "__main__":
    unittest.main()
