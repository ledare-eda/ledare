"""Pinned variables, which a lowering on native rows states its relations
from (a row's offset, $row.<name>): solved as the origin, and freed again
to ask how far the rows would have to move (Constraints.freed, lowest)."""

import unittest
from itertools import product

from ic.ledare.layout.routing.constraints import Constraints
from ic.ledare.layout.routing.metric import ConstraintError, Room, RowGap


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


if __name__ == "__main__":
    unittest.main()
