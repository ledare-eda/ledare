"""The metric solve's records: what the errors made from a conflict keep,
and each of a row's terms' axis and edge. The solve itself, its verdicts and
their faults, its tie-breaks and the rows that versions of HiGHS got wrong,
is held by the crates' tests (metric_tests.rs, cpsat_tests.rs and
constraints_tests.rs)."""

import unittest

from ic.ledare.layout.routing.lowering.metric import (
    Conflict,
    ConstraintError,
    Room,
    Row,
)
from ic.ledare.layout.routing.lowering.results import Band, Crossing
from ic.ledare.layout.routing.orders import SpatialOrder


class CarriedTest(unittest.TestCase):
    def test_the_errors_made_from_a_conflict_keep_what_its_room_reads(
        self,
    ) -> None:
        """What the room's request reads of a failed lowering, the orders
        that it stated and the crossings that its discovery found
        (passes.rs's `room_of`), stays on the errors made from its: located,
        noted, or led by what can't hold whatever the gaps."""
        row = Row((("p.y", 1),), 0, None, "order.p.q: p below q")
        conflict = Conflict((row,), 5, None, 10, "")
        error = ConstraintError.of(conflict, Room(None, conflict=conflict))
        error.orders = (SpatialOrder("left_to_right", ("p", "q")),)
        error.crossings = frozenset(
            {Crossing("p", "m2", Band("off", "$row.p", 0, 10, "$zero"))}
        )
        for copied in (
            error.located(str.upper),
            error.noted("a note"),
            error.whatever_the_gaps(),
        ):
            self.assertIsNot(copied, error)
            self.assertIs(copied.orders, error.orders)
            self.assertIs(copied.crossings, error.crossings)


class RowTest(unittest.TestCase):
    def test_a_row_gives_each_term_s_axis_and_edge(self) -> None:
        # Of each term, by its place: a point's coordinate's axis, a free
        # centre's among them; none for the lowering's other variables, a
        # row named x or y as any, a choice's binary and the origin; and
        # the cell's edge that a variable is.
        row = Row(
            (
                ("p.y", 1),
                ("$row.x", 1),
                ("$top", -1),
                ("$centre.c.x", 1),
                ("$choice.z.1", 5),
                ("$left", 1),
                ("$zero", 1),
            ),
            0,
            None,
            "a row of every kind of term",
        )
        self.assertEqual(row.axes, ("y", "", "", "x", "", "", ""))
        self.assertEqual(row.edges, ("", "", "top", "", "", "left", ""))


if __name__ == "__main__":
    unittest.main()
