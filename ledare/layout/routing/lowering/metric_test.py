# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The metric solve's records: what the errors made from a conflict keep,
the limits of its request among them; the failures that a client locates,
of their classes and records, which the lowering's message refuses; and each
of a row's terms' axis and edge. The solve itself, its verdicts and
their faults, its tie-breaks and the rows that versions of HiGHS got wrong,
is held by the crates' tests (metric_tests.rs, cpsat_tests.rs and
constraints_tests.rs)."""

import unittest

from ledare.layout.errors import LayoutError
from ledare.layout.routing.lowering import messages
from ledare.layout.routing.lowering.failures import Limit, Unseparated
from ledare.layout.routing.lowering.metric import (
    BoxDependent,
    Conflict,
    ConstraintError,
    OutOfBudget,
    Room,
    Row,
    Unanchored,
    WorkLimit,
    limits_of,
    name_limits,
    named_like,
)
from ledare.layout.routing.lowering.results import (
    Band,
    Crossing,
    Lack,
    Limits,
    Unproven,
)
from ledare.layout.routing.orders import SpatialOrder


class CarriedTest(unittest.TestCase):
    def test_the_errors_made_from_a_conflict_keep_what_its_room_reads(
        self,
    ) -> None:
        """What the room's request reads of a failed lowering, the orders
        that it stated and the crossings that its discovery found
        (passes.rs's `room_of`), and the limits that its request was solved
        at, which its result named, stay on the errors made from its:
        located, as a picture locates it, noted, or led by what can't hold
        whatever the gaps. Limits none a build's, 20 units, 200,000
        conflicts and 220, so that a copy that named a build's shows."""
        row = Row((("p.y", 1),), 0, None, "order.p.q: p below q")
        conflict = Conflict((row,), 5, None, 10, "")
        error = ConstraintError.of(conflict, Room(None, conflict=conflict))
        error.orders = (SpatialOrder("left_to_right", ("p", "q")),)
        error.crossings = frozenset(
            {Crossing("p", "m2", Band("off", "$row.p", 0, 10, "$zero"))}
        )
        limits = Limits(20.0, 200_000, 220.0)
        name_limits(error, limits)
        for copied in (
            error.located(str.upper),
            error.noted("a note"),
            error.whatever_the_gaps(),
        ):
            self.assertIsNot(copied, error)
            self.assertIs(copied.orders, error.orders)
            self.assertIs(copied.crossings, error.crossings)
            self.assertEqual(limits_of(copied), limits)

    def test_an_error_made_in_a_failures_place_names_its_limits(self) -> None:
        """An error that a caller raises in place of a failure of the
        lowering's (`named_like`), names the failure's limits; one
        made of an error that names none names none."""
        failure = LayoutError("the lowering's")
        limits = Limits(20.0, 200_000, 220.0)
        name_limits(failure, limits)
        self.assertEqual(
            limits_of(named_like(LayoutError("a picture's"), failure)), limits
        )
        self.assertIsNone(
            limits_of(named_like(LayoutError("a picture's"), LayoutError("other")))
        )


class LocatedTest(unittest.TestCase):
    """The lowering's failures that name its graph's things, located by a
    client: each of its class, its records and its limits kept, its text
    naming each thing as the client's `locate` says and ending with the
    client's notes; refused by the lowering's message as the client's."""

    def test_unanchored_and_box_dependent_name_each_variable_by_the_client(
        self,
    ) -> None:
        limits = Limits(20.0, 200_000, 220.0)
        for error, said in (
            (
                Unanchored(["v.y", "$row.x"]),
                "no lower anchor for [$row.x (row), v.y (via)]; add a spatial "
                "relation to a terminal or placed object\na note",
            ),
            (
                BoxDependent(["v.y", "$row.x"]),
                "the values that the metric solve found for [v.y (via), $row.x "
                "(row)] hold only with other coordinates beyond half its box, "
                "which nothing anchors: the box decides them\na note",
            ),
        ):
            with self.subTest(kind=type(error).__name__):
                name_limits(error, limits)
                found = error.located(
                    lambda n: f"{n} ({'row' if n.startswith('$') else 'via'})",
                    ("a note",),
                )
                self.assertIs(type(found), type(error))
                self.assertEqual(str(found), said)
                self.assertEqual(found.names, error.names)
                self.assertEqual(limits_of(found), limits)
                self.assertTrue(error.plain)
                self.assertFalse(found.plain)
                messages.failure_of(error)
                with self.assertRaisesRegex(TypeError, "a client's"):
                    messages.failure_of(found)
        # Unlocated, as the lowering says it.
        self.assertTrue(
            str(Unanchored(["v.y"])).startswith("no lower anchor for ['v.y']; ")
        )

    def test_a_work_limit_is_noted_of_its_class(self) -> None:
        for error in (
            WorkLimit("decide", "the wire length", Limit("work", 10.0), ()),
            OutOfBudget("decide", "", Limit("budget", 110.0), ()),
        ):
            with self.subTest(kind=type(error).__name__):
                found = error.noted("first").noted("second")
                self.assertIs(type(found), type(error))
                self.assertEqual(str(found), f"{error}\nfirst\nsecond")
                self.assertEqual(
                    (found.pass_, found.limit, found.open_),
                    (error.pass_, error.limit, error.open_),
                )
                with self.assertRaisesRegex(TypeError, "a client's"):
                    messages.failure_of(found)

    def test_an_unproven_separation_names_its_shapes_by_the_client(self) -> None:
        lacking = Unseparated("a", "m1", "x", "b", "m1", "y")
        error = Unproven(lacking, (Lack("a", "m1", "b", "m1"),))
        found = error.located(lambda n: f"{n} (here)", ("a note",))
        self.assertIs(type(found), Unproven)
        self.assertEqual(found.lacking, lacking)
        self.assertTrue(
            str(found).startswith(
                "a (here) (m1, x) and b (here) (m1, y) lack a proven separation"
            )
        )
        self.assertTrue(str(found).endswith("\na note"))
        with self.assertRaisesRegex(TypeError, "a client's"):
            messages.failure_of(found)
        messages.failure_of(error)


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
