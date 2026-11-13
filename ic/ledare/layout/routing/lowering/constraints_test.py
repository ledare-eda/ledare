"""Pinned variables, which a lowering on native rows states its relations
from (a row's offset, $row.<name>): solved as the origin, and freed again
to ask how far the rows would have to move (Constraints.freed, lowest)."""

import unittest
from itertools import product
from unittest.mock import patch

from ic.ledare.layout.routing.lowering import _cpsat
from ic.ledare.layout.routing.lowering.constraints import Constraints
from ic.ledare.layout.routing.lowering.metric import (
    CHOICE,
    BoxDependent,
    ConstraintError,
    IntegerMetric,
    Room,
    Row,
    RowGap,
    WorkLimit,
)


def _stated(c: Constraints) -> None:
    """A point in each of two rows' windows, an order between them across
    the channel, and a reflection of two points about the upper row."""
    c.add("$row.lower", "p", 100, "p within its window")
    c.add("p", "$row.lower", -300, "p within its window")
    c.add("$row.upper", "q", 0, "q within its window")
    c.add("q", "$row.upper", -200, "q within its window")
    c.add("p", "q", 1000, "q above p")
    c.reflected("r", "s", 400, "r and s about the upper row", rows=("$row.upper",))


class ConstraintsTest(unittest.TestCase):
    def test_pinned_variables_are_solved_as_the_origin(self) -> None:
        # The same relations stated from the origin, with the rows where
        # they are pinned: the same edges, sums and values, and no
        # variable of a row.
        pinned = Constraints(5, {"$row.lower": 0, "$row.upper": 1500})
        _stated(pinned)
        plain = Constraints(5)
        plain.add("$zero", "p", 100, "p within its window")
        plain.add("p", "$zero", -300, "p within its window")
        plain.add("$zero", "q", 1500, "q within its window")
        plain.add("q", "$zero", -1700, "q within its window")
        plain.add("p", "q", 1000, "q above p")
        plain.reflected("r", "s", 1900, "r and s about the upper row")
        self.assertEqual(pinned.edges, plain.edges)
        self.assertEqual(pinned.sums, plain.sums)
        self.assertEqual(pinned.variables, plain.variables)
        self.assertEqual(pinned.from_variable("$zero"), plain.from_variable("$zero"))

    def test_freed_rows_move_as_little_as_their_relations_let_them(self) -> None:
        # p >= 100 and q >= p + 1000 put q at 1100 at least, and q's window
        # is from the upper row's offset to 200 nm above it. Pinned 500 nm
        # apart, the rows leave q no room; freed, the upper row moves up by
        # 400, to 900, the least that puts q's window over 1100.
        c = Constraints(5, {"$row.lower": 0, "$row.upper": 500})
        _stated(c)
        with self.assertRaises(ConstraintError):
            c.check_differences()
        freed = c.freed(["$row.upper"])
        freed.add("$row.lower", "$row.upper", 500, "as far apart as placed")
        self.assertEqual(freed.lowest(["$row.upper"]), {"$row.upper": 900})
        # The reflection's centre moves with the row.
        self.assertEqual(freed.sums[0].terms, (("r", 1), ("s", 1), ("$row.upper", -1)))

    def test_a_point_that_is_its_own_image_stands_on_the_centre(self) -> None:
        # 2 a = 300 nm: a at 150, on the 5 nm grid; a centre half a step off
        # it, 2 a = 305 nm, has no point of the grid, which it says.
        c = Constraints(5)
        c.add("$zero", "a", 0, "a above the origin")
        c.reflected("a", "a", 300, "a about the centre")
        self.assertEqual(c.sums[0].terms, (("a", 2),))
        self.assertEqual(c.solve()["a"], 150)
        with self.assertRaisesRegex(
            ConstraintError, "^a about the centre: .* half a grid step off the grid$"
        ):
            Constraints(5).reflected("a", "a", 305, "a about the centre")

    def test_a_relations_source_is_its_rows_and_its_conflicts(self) -> None:
        # The graph's object that a relation comes from, by its name: on the
        # rows of reflections and of an equality, kept where the relations
        # are freed again and in a conflict of their differences; none for
        # a relation that gives none.
        c = Constraints(5, {"$row.upper": 0})
        c.reflected("r", "s", 400, "r, s", rows=("$row.upper",), source="pair")
        c.reflected_about("a", "b", "m", "a, b about m", source="free")
        c.at_least_apart("g", "a", "r", "a reaches r", source="reach")
        c.equal("p", "q", "p, q alike", source="alike")
        c.add("$zero", "p", 0, "p above the origin")
        for given in (c, c.freed(["$row.upper"])):
            self.assertEqual(
                [r.source for r in given.sums],
                ["pair", "free", "reach", "reach"],
            )
            self.assertEqual(
                {(e.before, e.after): e.source for e in given.edges},
                {("p", "q"): "alike", ("q", "p"): "alike", ("$zero", "p"): ""},
            )
            # The metric solve's rows, the edges' and the sums', keep theirs.
            self.assertEqual(
                {r.reason: r.source for r in given._metric().rows},
                {
                    "r, s": "pair",
                    "a, b about m": "free",
                    "a reaches r": "reach",
                    "p, q alike": "alike",
                    "p above the origin": "",
                    "coordinate origin": "",
                },
            )
        c.add("p", "q", 100, "q past p")
        with self.assertRaises(ConstraintError) as raised:
            c.check_differences()
        conflict = raised.exception.conflict
        assert conflict is not None
        self.assertEqual(
            {r.reason: r.source for r in conflict.rows},
            {"p, q alike": "alike", "q past p": ""},
        )

    def test_two_gaps_held_equal_are_a_sum_of_four_offsets(self) -> None:
        # Rows a, b, c, d from the top, each 100 nm tall, d pinned at 0:
        # the gap between a and b, a - b - 100, held equal to that between
        # c and d, c - d - 100, which has to be 400 nm at least. As low as
        # it can be, a stands where both are 400 nm, b 100 nm above c.
        c = Constraints(5, {"$row.d": 0})
        c.add("$row.d", "$row.c", 500, "c and d at least 400 nm apart")
        c.add("$row.c", "$row.b", 200, "b and c at least 100 nm apart")
        c.add("$row.b", "$row.a", 200, "a and b at least 100 nm apart")
        c.summed(
            (("$row.a", 1), ("$row.b", -1), ("$row.c", -1), ("$row.d", 1)),
            0,
            "the gap a to b as wide as c to d",
        )
        # d's offset, pinned, folds into the sum's bound.
        self.assertEqual(
            c.sums[0].terms, (("$row.a", 1), ("$row.b", -1), ("$row.c", -1))
        )
        found = c.lowest(["$row.b", "$row.c", "$row.a"])
        self.assertEqual(found, {"$row.b": 700, "$row.c": 500, "$row.a": 1200})
        with self.assertRaisesRegex(ConstraintError, "off the grid"):
            c.summed((("$row.a", 1),), 3, "a off the grid")

    def test_a_sum_is_replayed_freed_and_refused_where_pinned_it_fails(
        self,
    ) -> None:
        # Freed, the sum of four offsets is stated again with the rows free
        # (Constraints.freed replays what was added), d's still folded in;
        # of pinned variables alone, it holds or is refused where they stand.
        c = Constraints(5, {"$row.a": 900, "$row.b": 500, "$row.c": 400, "$row.d": 0})
        terms = (("$row.a", 1), ("$row.b", -1), ("$row.c", -1), ("$row.d", 1))
        c.summed(terms, 0, "the gap a to b as wide as c to d")
        self.assertEqual(c.sums, [])
        freed = c.freed(["$row.a", "$row.b", "$row.c"])
        self.assertEqual(
            freed.sums[0].terms, (("$row.a", 1), ("$row.b", -1), ("$row.c", -1))
        )
        with self.assertRaisesRegex(
            ConstraintError, "^the gap c to d as wide as a to b: it doesn't hold"
        ):
            c.summed(terms, 100, "the gap c to d as wide as a to b")

    def test_distances_by_tied_classes_are_the_longest_paths(self) -> None:
        # a = b + 3 ties a and b in one class, c >= a + 2, c <= 10 leads to
        # the origin and a row's offset is after c: each distance, through
        # the classes, or into the origin and the row from all of them, is
        # the longest path from its variable, and again once an order grows.
        c = Constraints(1)
        c.add("b", "a", 3, "a = b + 3")
        c.add("a", "b", -3, "a = b + 3")
        c.add("a", "c", 2, "c after a")
        c.add("c", "$zero", -10, "c before 10")
        c.add("c", "$row.top", 1, "the row after c")
        names = ("$zero", "$row.top", "a", "b", "c")
        for grown, (to_c, to_zero) in ((False, (5, -5)), (True, (7, -3))):
            if grown:
                c.add("a", "c", 4, "c further after a")
            self.assertEqual(
                (c.distance("b", "c"), c.distance("b", "$zero")), (to_c, to_zero)
            )
            for before, after in product(names, repeat=2):
                with self.subTest(grown=grown, before=before, after=after):
                    self.assertEqual(
                        c.distance(before, after), c.from_variable(before).get(after)
                    )

    def test_lowest_with_a_reflection_takes_the_last_lowest_first(self) -> None:
        # a + b = 2 c: the solve's sums need the metric solve. The last
        # name is as low as it can be first (c at 100, where a and b, each
        # at least 100, stand together), then each before it in turn.
        c = Constraints(1)
        c.add("$zero", "a", 100, "a")
        c.add("$zero", "b", 100, "b")
        c.add("a", "b", 0, "b right of a")
        c.reflected_about("a", "b", "c", "a and b about c")
        self.assertEqual(c.lowest(["a", "b", "c"]), {"a": 100, "b": 100, "c": 100})

    def test_values_that_the_box_decides_are_refused(self) -> None:
        # a - t = 50000 and y = 75000 t: a's least, 21367, is where y
        # reaches the box's edge, and no point within half the box holds a
        # there, so the box, not the relations, decides it.
        for least in (False, True):
            with self.subTest(least=least):
                c = Constraints(1)
                c.summed((("a", 1), ("t", -1)), 50000, "a past t")
                c.summed((("y", 1), ("t", -75000)), 0, "y with t")
                with self.assertRaisesRegex(BoxDependent, r"\['a'\]"):
                    if least:
                        c.least({"a": 1}, {}, [])
                    else:
                        c.lowest(["a"])

    def test_values_of_differences_need_a_witness_too(self) -> None:
        # Differences alone: their least values, all at once, are a point
        # that meets every relation, the witness where every variable
        # stands within half the box. Else the metric is asked whether
        # another point holds the values within it: none, with b's least
        # beyond it above; one, with u's least beyond it below, or with w,
        # which nothing bounds below.
        half = _cpsat.BOX // 2
        cases = {
            "within": [("$zero", "b", half, "b far up")],
            "above": [("$zero", "b", half + 1, "b too far up")],
            "below": [("$zero", "u", -half - 1, "u not too far down")],
            "free": [("w", "a", 0, "a above w")],
        }
        anchored = IntegerMetric.anchored
        for case, relations in cases.items():
            with self.subTest(case=case):
                c = Constraints(1)
                c.add("$zero", "a", 10, "a past 10")
                for relation in relations:
                    c.add(*relation)
                with patch.object(
                    IntegerMetric, "anchored", autospec=True, side_effect=anchored
                ) as asked:
                    if case == "above":
                        with self.assertRaisesRegex(BoxDependent, r"\['a'\]"):
                            c.lowest(["a"])
                    else:
                        self.assertEqual(c.lowest(["a"]), {"a": 10})
                self.assertEqual(asked.call_count, case != "within")

    def test_lowest_without_a_point_raises_without_narrowing(self) -> None:
        c = Constraints(1)
        c.add("$zero", "a", 100, "a")
        c.add("$zero", "b", 0, "b")
        c.reflected("a", "b", 50, "a + b")
        with self.assertRaises(ConstraintError) as caught:
            c.lowest(["a", "b"])
        self.assertIsNone(caught.exception.conflict)


class RoomTest(unittest.TestCase):
    def conflict(self) -> ConstraintError:
        c = Constraints(5)
        c.add("$zero", "a", 100, "a after the origin")
        c.add("a", "$zero", -50, "a before 50")
        with self.assertRaises(ConstraintError) as caught:
            c.solve()
        return caught.exception

    def test_a_room_that_cant_be_found_leaves_the_conflict(self) -> None:
        # The room is found when the message is asked for; a fault in
        # finding it says so, after the conflict, rather than hiding it.
        error = self.conflict()
        assert error.conflict is not None

        def broken() -> Room | None:
            raise KeyError("$row.tail")

        faulty = ConstraintError.of(error.conflict, broken)
        message = str(faulty)
        self.assertTrue(message.startswith(str(error)), message)
        self.assertTrue(
            message.endswith(
                "\nThe room between the rows that they need couldn't be found: "
                "KeyError: '$row.tail'"
            ),
            message,
        )
        self.assertIsNone(faulty.room)

    def test_a_room_that_runs_into_a_work_limit_raises_it(self) -> None:
        # A limit on the metric solve's work propagates, where finding the
        # room runs into it too, rather than reading as a room unfound.
        error = self.conflict()
        assert error.conflict is not None

        def limited() -> Room | None:
            raise WorkLimit("the metric solve exceeded its budget")

        faulty = ConstraintError.of(error.conflict, limited)
        with self.assertRaisesRegex(WorkLimit, "exceeded its budget"):
            faulty.room
        with self.assertRaisesRegex(WorkLimit, "exceeded its budget"):
            str(faulty)

    def test_a_room_that_cant_be_found_is_said_by_its_copies(self) -> None:
        # Located or noted, each says it (and by line after draw's turns:
        # room_test).
        error = self.conflict()
        assert error.conflict is not None

        def broken() -> Room | None:
            raise KeyError("$row.tail")

        faulty = ConstraintError.of(error.conflict, broken)
        self.assertIsNone(faulty.room)
        said = "couldn't be found: KeyError: '$row.tail'"
        for copy in (faulty.located(lambda name: name), faulty.noted("(a note)")):
            with self.subTest(copy=copy):
                self.assertTrue(str(copy).endswith(said), str(copy))

    def test_whatever_the_gaps_leads_with_the_rooms_conflict(self) -> None:
        # Where the room says that no gaps would do, with the constraints
        # that can't hold whatever the gaps, the error leads with those;
        # with a room of gaps, or none, it stays as it is.
        error = self.conflict()
        assert error.conflict is not None
        freed = self.conflict().conflict
        assert freed is not None
        nowhere = ConstraintError.of(error.conflict, Room(None, conflict=freed))
        led = nowhere.whatever_the_gaps()
        self.assertIs(led.conflict, freed)
        self.assertEqual(
            str(led),
            freed.describe(
                lead="contradictory geometry constraints, whatever the gaps "
                "between the rows, every row's order and x kept"
            ),
        )
        room = Room((RowGap("upper", "lower", 160, 445, True),))
        for kept in (ConstraintError.of(error.conflict, room), error):
            with self.subTest(room=kept.room):
                self.assertIs(kept.whatever_the_gaps(), kept)

    def test_a_note_keeps_the_room(self) -> None:
        # A note goes after the conflict, and the room, with its text, stays.
        error = self.conflict()
        assert error.conflict is not None
        room = Room((RowGap("upper", "lower", 160, 445),))
        noted = ConstraintError.of(error.conflict, room).noted("(a note)")
        self.assertIs(noted.room, room)
        self.assertEqual(
            str(noted),
            f"{error}\n(a note)\nMore room between the rows would let them all "
            "hold, at the least upper to lower 445 nm (placed 160): "
            "Layout.place_rows's gaps=[445] nm, top to bottom.",
        )


def _boxed(c: Constraints, low: int, high: int) -> None:
    """x, a column 100 nm wide (x - 50 to x + 50), between ``low`` and
    ``high`` nm, which a wire's length pulls to the origin; and a choice
    that keeps it off a gate from -200 to 200 nm: left of it, or right of
    it."""
    c.add("$zero", "x", low, "x from low")
    c.add("x", "$zero", -high, "x up to high")
    c.at_least_apart("length", "x", "$zero", "x's wire")
    c.objective["length"] = 1
    c.ties = ["x"]
    c.one_of(
        "gate",
        [
            [("x", "$zero", 200 + 50, "x left of the gate", ("x",))],
            [("$zero", "x", 200 + 50, "x right of the gate", ("x",))],
        ],
        "x off the gate",
        ("x",),
        big=10_000,
    )


class ChoiceTest(unittest.TestCase):
    def test_the_solve_chooses_the_option_that_its_objective_and_ties_give(
        self,
    ) -> None:
        # Pulled to the origin, x stands as near it as an option lets it:
        # right of the gate where low keeps it from the left, left where
        # high keeps it from the right, and on a tie, the lower of the two,
        # which the tie-break takes.
        for low, high, want in (
            (-100, 1000, 250),
            (-1000, 100, -250),
            (-1000, 1000, -250),
        ):
            with self.subTest(low=low, high=high):
                c = Constraints(5)
                _boxed(c, low, high)
                self.assertEqual(len(c.choices), 1)
                solved = c.settle(c.solve())
                self.assertEqual(solved["x"], want)
                # Settled, the choice is the option that x stands in, a
                # difference, and its binaries are gone.
                self.assertEqual(c.choices, [])
                self.assertFalse(any(n.startswith(CHOICE) for n in solved))
                self.assertFalse(any(n.startswith(CHOICE) for n in c.variables))
                word = "right" if want > 0 else "left"
                self.assertIn(f"x {word} of the gate", [e.reason for e in c.edges])

    def test_options_that_the_pinned_variables_decide(self) -> None:
        # An option that a pinned row's offset makes false is left out, and
        # one left with a single option is its difference; an option that
        # holds wherever the point is holds the whole choice.
        c = Constraints(5, {"$row.pair": 1000})
        c.one_of(
            "one",
            [
                [("$row.pair", "$zero", 0, "the row below the origin", ())],
                [("$zero", "x", 300, "x right of 300", ())],
            ],
            "one of two",
            big=10_000,
        )
        self.assertEqual(c.choices, [])
        self.assertEqual([e.reason for e in c.edges], ["x right of 300"])
        held = Constraints(5, {"$row.pair": 1000})
        held.one_of(
            "two",
            [
                [("$zero", "$row.pair", 500, "the row above 500", ())],
                [("$zero", "x", 300, "x right of 300", ())],
            ],
            "one of two",
            big=10_000,
        )
        self.assertEqual((held.choices, held.edges, held.sums), ([], [], []))

    def test_a_choice_that_cant_hold_says_so_whichever_option_it_takes(
        self,
    ) -> None:
        # Held between -100 and 100 nm, x fits neither beside the gate:
        # the conflict is the choice's rows and the bounds that rule out
        # each option, shown as the relations that they state.
        c = Constraints(5)
        _boxed(c, -100, 100)
        with self.assertRaises(ConstraintError) as raised:
            c.solve()
        text = str(raised.exception)
        self.assertIn("whichever of its options each choice among them takes", text)
        self.assertIn("x left of the gate: x <= -0.25 um (option 1)", text)
        self.assertIn("x right of the gate: x >= 0.25 um (option 2)", text)
        self.assertIn("x off the gate: one of its options 1 to 2 holds", text)
        self.assertIn("x from low: x >= -0.1 um", text)
        self.assertIn("x up to high: x <= 0.1 um", text)
        self.assertNotIn("grid", text)

    def test_freed_states_a_choice_whole_for_the_least_room(self) -> None:
        # A track t off a row's gates, from the row's offset to 100 nm above
        # it: below them (t + 10 <= row) or above them (t - 10 >= row +
        # 100). The row is placed at 300 nm, where t, from 400 to 1000 nm,
        # stands only above, which is all that the solve is given; but u
        # needs the row at 950 nm at least, where t stands only below. Freed,
        # the room replays the choice whole, and the row moves to 950 nm, the
        # least; with the option left out, no room would let them hold.
        def stated(c: Constraints, left: list[int] | None) -> Constraints:
            c.add("$zero", "t", 400, "t from 400")
            c.add("t", "$zero", -1000, "t up to 1000")
            c.add("$row.lower", "u", 50, "u above the lower row")
            c.add("u", "$row.upper", 900, "the row 900 nm above u")
            c.one_of(
                "track",
                [
                    [("t", "$row.upper", 10, "t below the gates", ())],
                    [("$row.upper", "t", 110, "t above the gates", ())],
                ],
                "t off the gates",
                big=10_000,
                left=left,
            )
            return c

        placed = stated(Constraints(5, {"$row.lower": 0, "$row.upper": 300}), [1])
        self.assertIn("t above the gates", [e.reason for e in placed.edges])
        self.assertEqual(placed.choices, [])
        freed = placed.freed(["$row.upper"])
        freed.add("$row.lower", "$row.upper", 300, "as far apart as placed")
        self.assertEqual(len(freed.choices), 1)
        self.assertEqual(freed.lowest(["$row.upper"]), {"$row.upper": 950})
        # The choice as the placed rows leave it, stated so with the row
        # free: no room.
        pruned = stated(Constraints(5, {"$row.lower": 0}), [1])
        pruned.add("$row.lower", "$row.upper", 300, "as far apart as placed")
        with self.assertRaises(ConstraintError):
            pruned.lowest(["$row.upper"])

    def test_transient_rows_hold_in_the_solve_until_settled(self) -> None:
        # x, pulled to the origin, stands at least 500 nm from it, on the
        # side that a binary of the transient rows' own picks: at -500 nm,
        # the lower of the two that its length ties. Settled, the rows and
        # the binary are gone, and the room's relations don't have them.
        c = Constraints(5)
        c.add("$zero", "x", -1000, "x from -1000")
        c.add("x", "$zero", -1000, "x up to 1000")
        c.at_least_apart("length", "x", "$zero", "x's wire")
        c.objective["length"] = 1
        c.ties = ["x"]
        side = f"{CHOICE}side.0"
        c.transient(
            [
                Row((("x", 1), (side, -400)), -300, None, "x right where side"),
                Row((("x", -1), (side, 400)), 100, None, "x left elsewhere"),
            ],
            [side],
        )
        self.assertEqual([m for m, _ in c.added][-1], "at_least_apart")
        solved = c.settle(c.solve())
        self.assertEqual(solved["x"], -500)
        self.assertNotIn(side, solved)
        self.assertEqual(c.auxiliary, set())
        self.assertNotIn(side, c.variables)
        self.assertEqual([r.reason for r in c.sums], ["x's wire", "x's wire"])


if __name__ == "__main__":
    unittest.main()
