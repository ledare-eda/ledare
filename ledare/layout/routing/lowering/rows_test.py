# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Retained request/result records and lazy room callbacks: immutable caller
snapshots, diagnostic point names, and errors that preserve their conflict
when their room is found, unavailable, or fails."""

from __future__ import annotations

import unittest
from collections.abc import Callable
from types import MappingProxyType
from typing import cast
from unittest import mock

from ledare.layout.geometry import Rect
from ledare.layout.routing.lowering.failures import Limit, Undetermined
from ledare.layout.routing.lowering.metric import (
    Conflict,
    ConstraintError,
    Room,
    RoomUnfound,
    Row,
    RowGap,
    Unanchored,
    WorkLimit,
)
from ledare.layout.routing.lowering.results import (
    Before,
    Candidates,
    Clusters,
    Discovery,
    Found,
    Ruled,
    RuledOut,
)
from ledare.layout.routing.lowering.rows import Object
from ledare.layout.routing.orders import SpatialOrder


class ObjectTest(unittest.TestCase):
    def test_an_object_holds_none_of_what_its_caller_gave_it(self) -> None:
        # A list of layers, as a caller that disregards the type may give,
        # and a dict of spaces, both the caller's, changed after the record
        # is made: the record keeps what they were.
        layers = ["m1", "m3"]
        spaces = {"m3": 1200}
        o = Object(
            Rect(0, 0, 4000, 2000),
            cast("tuple[str, ...]", layers),
            spaces,
            "cc",
            "bound",
        )
        layers.append("m4")
        spaces["m3"] = 0
        spaces["m4"] = 300
        self.assertEqual(o.layers, ("m1", "m3"))
        self.assertIsInstance(o.layers, tuple)
        self.assertEqual(dict(o.spaces), {"m3": 1200})
        self.assertIsInstance(o.spaces, MappingProxyType)
        self.assertEqual(
            (o.rect, o.row, o.role, o.net), (Rect(0, 0, 4000, 2000), "cc", "bound", "")
        )

    def test_an_object_without_layers_or_spaces_has_none(self) -> None:
        # Of no row: no row, role or net; every layer, as no layers say.
        o = Object(Rect(0, 0, 1, 1))
        self.assertEqual(
            (o.layers, dict(o.spaces), o.row, o.role, o.net), ((), {}, "", None, "")
        )


def conflict_error() -> ConstraintError:
    # a >= 20 and -a >= -10 in 5 nm units add to 0 >= 50 nm.
    # The callback API needs the record, not a solver invocation.
    conflict = Conflict(
        (
            Row((("a", 1),), 20, None, "a after the origin"),
            Row((("a", -1),), -10, None, "a before 50"),
        ),
        5,
        (1, 1),
        2,
    )
    return ConstraintError.of(conflict)


class RoomTest(unittest.TestCase):
    def test_a_room_that_cant_be_found_leaves_the_conflict(self) -> None:
        # The room is found when the message is asked for; a fault in
        # finding it says so, after the conflict, rather than hiding it.
        error = conflict_error()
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
        # room runs into it too, rather than reading as a room unfound; the
        # error's message says it in the conflict's place, as the limit met
        # where the room is found at once is raised there, rather than
        # raising it as it is said (room_test).
        error = conflict_error()
        assert error.conflict is not None
        limit = WorkLimit.of("room", "", Limit("budget", 110.0), ())

        def limited() -> Room | None:
            raise limit

        faulty = ConstraintError.of(error.conflict, limited)
        with self.assertRaisesRegex(WorkLimit, "exceeded its budget"):
            faulty.room
        self.assertEqual(str(faulty), str(limit))

    def test_another_failure_of_reading_the_room_isnt_said_as_a_limit(
        self,
    ) -> None:
        # The message says a work limit met finding the room in the
        # conflict's place, and nothing else that reading the room raises,
        # which propagates. `room` itself turns any other failure of
        # finding the room into a room unfound, so the seam is the property:
        # read, it raises a sentinel.
        error = conflict_error()
        assert error.conflict is not None
        faulty = ConstraintError.of(error.conflict, lambda: None)
        sentinel = RuntimeError("not a work limit")
        with (
            mock.patch.object(
                ConstraintError,
                "room",
                new_callable=mock.PropertyMock,
                side_effect=sentinel,
            ),
            self.assertRaises(RuntimeError) as raised,
        ):
            str(faulty)
        self.assertIs(raised.exception, sentinel)

    def test_a_room_that_cant_be_found_is_said_by_its_copies(self) -> None:
        # Located or noted, each says it (and by line after draw's turns:
        # room_test).
        error = conflict_error()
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
        error = conflict_error()
        assert error.conflict is not None
        freed = conflict_error().conflict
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
        error = conflict_error()
        assert error.conflict is not None
        room = Room((RowGap("upper", "lower", 160, 445),))
        noted = ConstraintError.of(error.conflict, room).noted("(a note)")
        self.assertIs(noted.room, room)
        self.assertEqual(
            str(noted),
            f"{error}\n(a note)\nMore room between the rows would let them all "
            "hold, at the least upper to lower 445 nm (placed 160): "
            "rows' gaps=[445] nm, top to bottom.",
        )


class UndeterminedRoomTest(unittest.TestCase):
    def test_a_room_that_its_solve_couldnt_determine_says_why_and_no_gaps(
        self,
    ) -> None:
        # A room whose solve couldn't determine its gaps (`undetermined`)
        # gives none, saying why, neither that some gaps would do nor that
        # none would: where its least gaps depend on the box, or where its
        # solve is unanchored, of the rows or of the rows and the frames.
        box = (
            "its least gaps depend on the metric solver's box: at them, some "
            "coordinates stand only beyond half of it, where nothing anchors them"
        )
        unanchored = "its solve is unanchored: nothing anchors ['$row.upper']"
        for why, said in (
            (Undetermined(), box),
            (Undetermined(("$row.upper",)), unanchored),
        ):
            for framed, where in (
                (False, "the rows"),
                (True, "the rows and the frames"),
            ):
                with self.subTest(said=said, framed=framed):
                    room = Room(None, framed=framed, undetermined=why)
                    self.assertEqual(
                        room.describe(),
                        f"The room between {where} could not be determined because "
                        f"{said}. No gaps are recommended.",
                    )
        # Without it, a room of no gaps and no conflict says that no gaps
        # would let them hold, which an undetermined room mustn't say.
        self.assertEqual(
            Room(None).describe(),
            "More room between the rows wouldn't let them all hold.",
        )


class UnfoundTest(unittest.TestCase):
    def test_a_room_that_couldnt_be_found_is_said_where_it_says_why(self) -> None:
        # The room's function raises RoomUnfound: with why, the error says
        # so after its conflict; with nothing, it says its conflict alone,
        # as an error with no room does.
        row = Row((("p.y", 1),), 0, None, "order.p.q: p below q")
        conflict = Conflict((row,), 5, None, 10, "")
        said = conflict.describe()

        def unfound(why: str) -> Callable[[], Room | None]:
            def find() -> Room | None:
                raise RoomUnfound(why)

            return find

        self.assertEqual(str(ConstraintError.of(conflict, unfound(""))), said)
        self.assertEqual(
            str(ConstraintError.of(conflict, unfound("no rows"))),
            f"{said}\nThe room between the rows that they need couldn't be found: "
            "no rows",
        )


class PointRecordTest(unittest.TestCase):
    def test_an_unanchored_error_gives_each_variable_as_a_point_and_an_axis(
        self,
    ) -> None:
        # A point's coordinate as the point, its name dotted as it may be,
        # and its axis, by its suffix, a free centre's among them; another
        # variable whole and with no axis: the lowering's own, its name begun
        # with $, the offset of a row named x as of a row named otherwise,
        # or one with nothing before its suffix.
        error = Unanchored(
            ["v.y", "end.C27.load+2.x", "$centre.pair.x", "$row.x", "$row.upper", "y"]
        )
        self.assertEqual(
            error.points,
            (
                ("$centre.pair", "x"),
                ("$row.upper", ""),
                ("$row.x", ""),
                ("end.C27.load+2", "x"),
                ("v", "y"),
                ("y", ""),
            ),
        )


class DiscoveryRecordTest(unittest.TestCase):
    def test_discovery_snapshots_mutable_groups_passes_and_selection(self) -> None:
        # Constructors copy caller collections; clearing them cannot alter
        # a returned discovery or the data later supplied to a drawing.
        groups = [["v"]]
        gaps = {"via1": (360, 405)}
        before = {("v", "via1"): Before(frozenset({"old"}), True)}
        pairs = {("via1", frozenset(("v", "u")))}
        tight = {("v", "via1")}
        forced = [SpatialOrder("left_to_right", ("u", "v"))]
        alternatives = [[SpatialOrder("bottom_to_top", ("v", "u"))]]
        conflict = Conflict((Row((("v.x", 1),), 1, None, "r"),), 5, (1,), 1)
        ruled = Ruled(SpatialOrder("left_to_right", ("v", "w")), conflict)
        relations = [ruled]
        items = ["v", "w"]
        ruled_out = [
            RuledOut(
                cast("tuple[str, ...]", items), cast("tuple[Ruled, ...]", relations)
            )
        ]
        found = Found(
            Clusters(frozenset(pairs), gaps, frozenset(tight), before),
            Candidates(
                cast("tuple[SpatialOrder, ...]", forced),
                cast("tuple[tuple[SpatialOrder, ...], ...]", alternatives),
                cast("tuple[RuledOut, ...]", ruled_out),
            ),
            pass_="decide",
        )
        passes = [found]
        discovery = Discovery(
            cast("tuple[tuple[str, ...], ...]", groups),
            cast("tuple[Found, ...]", passes),
        )
        groups[0].clear()
        groups.clear()
        passes.clear()
        gaps.clear()
        before.clear()
        pairs.clear()
        tight.clear()
        forced.clear()
        alternatives[0].clear()
        alternatives.clear()
        items.clear()
        relations.clear()
        ruled_out.clear()
        self.assertIsInstance(discovery.groups, tuple)
        self.assertIsInstance(discovery.groups[0], tuple)
        self.assertIsInstance(discovery.passes, tuple)
        assert found.candidates is not None
        self.assertIsInstance(found.candidates.forced, tuple)
        self.assertIsInstance(found.candidates.pairs[0], tuple)
        self.assertIsInstance(found.candidates.ruled_out[0].relations, tuple)
        self.assertIsInstance(clusters_before := found.clusters, Clusters)
        assert clusters_before is not None
        self.assertIsInstance(clusters_before.before, MappingProxyType)
        self.assertEqual(discovery.groups, (("v",),))
        self.assertEqual(len(discovery.passes), 1)
        clusters = discovery.passes[0].clusters
        assert clusters is not None
        self.assertEqual(dict(clusters.gaps), {"via1": (360, 405)})
        self.assertIsInstance(clusters.gaps, MappingProxyType)
        self.assertEqual(clusters.pairs, frozenset({("via1", frozenset(("v", "u")))}))
        self.assertEqual(clusters.tight, frozenset({("v", "via1")}))
        self.assertEqual(
            dict(clusters.before), {("v", "via1"): Before(frozenset({"old"}), True)}
        )
        self.assertEqual(
            found.candidates,
            Candidates(
                (SpatialOrder("left_to_right", ("u", "v")),),
                ((SpatialOrder("bottom_to_top", ("v", "u")),),),
                (RuledOut(("v", "w"), (ruled,)),),
            ),
        )

    def test_a_discovery_keeps_each_pass_that_found_anything(self) -> None:
        # A pass that found nothing is left out whichever pass it is, though
        # it names one: a `then` that kept every found that differs from an
        # empty one of another pass would keep the draw pass's here.
        found = Found(candidates=Candidates(), pass_="decide")
        then = Discovery((("v",),)).then(
            Found(pass_="single_cut"), found, Found(pass_="draw")
        )
        self.assertEqual(then, Discovery((("v",),), (found,)))


class LazyRoomTest(unittest.TestCase):
    def test_room_callback_runs_once_on_text_or_room_access(self) -> None:
        for text_first in (False, True):
            calls: list[str] = []
            room = Room((RowGap("upper", "lower", 160, 445, True),))

            def find() -> Room:
                calls.append("room")
                return room

            conflict = conflict_error().conflict
            assert conflict is not None
            error = ConstraintError.of(conflict, find)
            self.assertEqual(calls, [])
            if text_first:
                self.assertIn("More room between the rows", str(error))
            self.assertEqual(error.room, room)
            self.assertIn("More room between the rows", str(error))
            self.assertEqual(error.room, room)
            self.assertEqual(calls, ["room"])

    def test_callback_fault_is_said_after_the_original_conflict(self) -> None:
        conflict = conflict_error().conflict
        assert conflict is not None

        def broken() -> Room | None:
            raise RuntimeError("a fault")

        error = ConstraintError.of(conflict, broken)
        self.assertEqual(
            str(error),
            f"{conflict.describe()}\nThe room between the rows that they need couldn't be found: RuntimeError: a fault",
        )
        self.assertIsNone(error.room)


if __name__ == "__main__":
    unittest.main()
