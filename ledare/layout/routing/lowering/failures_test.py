# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the texts of the lowering's failures (`failures`), each rendered
from what the failure holds, word for word as the passes composed them
before: a constraint that can't hold with no conflict, by its kind and its
constraint's reason; a conflict's lead; what the proof lacks between two
shapes, its first pair and the count of the others, and where the pair's
every relation the differences ruled out, each relation's rows in place of
the advice to add an order; and why a room's gaps couldn't be determined or
its room found; each name of an unproven separation's named by a client's
`locate`. And a work limit's, of its record: its pass, the limit at its
value, what it solved and what each kind of the metric's calls spent, and
what its pass left open."""

from __future__ import annotations

import decimal
import sys
import unittest

from ledare.layout.routing.lowering import failures
from ledare.layout.routing.lowering.failures import (
    KINDS,
    Corner,
    Limit,
    OpenChoices,
    OpenPair,
    OrderKinds,
    Spent,
    Undetermined,
    Unfilled,
    Unfound,
    Unseparated,
)
from ledare.layout.routing.lowering.metric import Conflict, Row
from ledare.layout.routing.lowering.results import Ruled, RuledOut
from ledare.layout.routing.orders import SpatialOrder

_AFTER = (
    "add a spatial order between the relevant segments, junctions or placed objects"
)


class HeldTest(unittest.TestCase):
    def test_each_kind_says_its_constraint_s_reason(self) -> None:
        for kind, said in (
            ("unheld", "the metric solve's rows can't all hold"),
            ("reflection_grid", "r: reflection is incompatible with the grid"),
            (
                "own_image",
                "r: a point that is its own image stands on the centre, which is "
                "half a grid step off the grid",
            ),
            ("off_grid", "r: the relation is off the grid"),
            ("not_where", "r: it doesn't hold where they stand"),
            ("run_cycle", "contradictory geometry: directed straight-run cycle"),
        ):
            with self.subTest(kind=kind):
                self.assertEqual(failures.held(kind, "r"), said)

    def test_a_conflict_leads_by_its_kind(self) -> None:
        self.assertEqual(
            failures.LEADS["conflict"], "contradictory geometry constraints"
        )
        self.assertEqual(
            failures.LEADS["rows"],
            "contradictory geometry constraints, whatever the gaps between the "
            "rows, every row's order and x kept",
        )
        self.assertEqual(
            failures.LEADS["frames"],
            "contradictory geometry constraints, whatever the gaps between the "
            "rows and the frames, every row's order and x within its frame kept",
        )


class LackingTest(unittest.TestCase):
    def test_a_corner_says_its_rule_and_distance(self) -> None:
        for kind, rule in (("space", "space"), ("width", "least width")):
            with self.subTest(kind=kind):
                self.assertEqual(
                    str(Corner("a", "b", "m1", "x", 120, kind, 230)),
                    "a (m1, x) and b (m1, x): the net's metal meets itself corner "
                    f"to corner there 0.12 um apart, under m1's {rule} of 0.23 "
                    f"um, which DRC finds as a {kind}; {_AFTER} that keeps them "
                    "apart, or change the explicit path. No detour was chosen.",
                )

    def test_an_unfilled_gap_says_why_no_fill_closes_it(self) -> None:
        fill = "one of them is a fill, which isn't filled against other shapes in turn"
        narrow = (
            "their common extent across it, 0.1 um, is under m2's least width, "
            "0.28 um, which a fill would be"
        )
        for is_fill, across, why in (
            (False, None, "no fill closes it"),
            (True, None, fill),
            (False, 100, narrow),
            (True, 100, f"{fill} and {narrow}"),
        ):
            with self.subTest(fill=is_fill, across=across):
                self.assertEqual(
                    str(
                        Unfilled(
                            "a", "x", "b", "y", "m2", 100, 280, is_fill, across, 280
                        )
                    ),
                    "a (m2, x) and b (m2, y), which the proof takes as one "
                    "conductor, face each other 0.1 um apart, under m2's space of "
                    f"0.28 um, and nothing fills the gap between them: {why}; "
                    f"{_AFTER} that keeps them apart, or change the explicit path. "
                    "No detour was chosen.",
                )

    def test_an_unseparated_pair_says_what_its_gap_is_of(self) -> None:
        pair = ("a", "m1", "x", "b", "m2", "y")
        for lacking, by in (
            (Unseparated(*pair), ""),
            (
                Unseparated(*pair, "top_plate"),
                " from a MIM top plate (or proven enclosure of the whole plate)",
            ),
            (
                Unseparated(*pair, "bottom_plate", 500),
                " of 0.5 um from a MIM capacitor's bottom plate on another net",
            ),
            (
                Unseparated(*pair, "spacing", 400, "spacing(x, y)"),
                " of 0.4 um, by spacing(x, y)",
            ),
            (Unseparated(*pair, "array", 300), " of 0.3 um, as cuts of an array"),
            (
                Unseparated(*pair, one_net=True),
                ", as shapes of one net that the routing doesn't join on m1",
            ),
            (
                Unseparated(*pair, "array", 300, one_net=True),
                " of 0.3 um, as cuts of an array, as shapes of one net that the "
                "routing doesn't join on m1",
            ),
        ):
            with self.subTest(by=lacking.by, one_net=lacking.one_net):
                self.assertEqual(
                    str(lacking),
                    f"a (m1, x) and b (m2, y) lack a proven separation{by}; "
                    f"{_AFTER}, or change the explicit path. No detour was chosen.",
                )

    def test_unproven_counts_the_other_pairs(self) -> None:
        lacking = Unseparated("a", "m1", "x", "b", "m1", "y")
        said = (
            f"a (m1, x) and b (m1, y) lack a proven separation; {_AFTER}, or "
            "change the explicit path. No detour was chosen."
        )
        for others, more in (
            (0, ""),
            (1, " (1 more pair lacks one too)"),
            (3, " (3 more pairs lack one too)"),
        ):
            with self.subTest(others=others):
                self.assertEqual(failures.unproven(lacking, others), said + more)


def _crossing() -> RuledOut:
    """Two wires that cross on m1, as passes_tests.rs's `crossing` draws
    them, a bar of net y and a column of net x, on a 5 nm grid: two of the
    pair's relations, each with its rows (open_orders.rs's `ruling`), and
    a third, above, by two rows of its own, each of m1 alone."""
    return RuledOut(
        ("bar", "col1"),
        (
            Ruled(
                SpatialOrder(
                    "bottom_to_top",
                    ("col2", "bar"),
                    "completed: col2 below bar",
                    ("m1",),
                    own=True,
                ),
                Conflict(
                    (
                        Row(
                            (("a.y", 1), ("q.y", -1)),
                            56,
                            None,
                            "order completed: col2 below bar: col2 below bar on m1",
                            ("col2", "bar"),
                        ),
                        Row((("a.y", -1),), 0, None, "a: native m1 pin window upper y"),
                        Row(
                            (("q.y", 1),), 214, None, "q: native m1 pin window lower y"
                        ),
                    ),
                    5,
                    (1, 1, 1),
                    9,
                ),
            ),
            Ruled(
                SpatialOrder(
                    "left_to_right",
                    ("bar", "col1"),
                    "completed: bar left of col1",
                    ("m1",),
                    own=True,
                ),
                Conflict(
                    (
                        Row(
                            (("p.x", 1), ("b.x", -1)),
                            56,
                            None,
                            "order completed: bar left of col1: bar left of col1 on m1",
                            ("bar", "col1"),
                        ),
                        Row(
                            (("p.x", -1),),
                            -186,
                            None,
                            "p: native m1 pin window upper x",
                        ),
                        Row(
                            (("b.x", 1),), 300, None, "b: native m1 pin window lower x"
                        ),
                    ),
                    5,
                    (1, 1, 1),
                    9,
                ),
            ),
            Ruled(
                SpatialOrder("top_to_bottom", ("col1", "bar"), layers=("m1",)),
                Conflict(
                    (
                        Row((("q.y", 1),), 1, None, "q at least 5 nm up"),
                        Row((("q.y", -1),), 0, None, "q at most at 0"),
                    ),
                    5,
                    (1, 1),
                    9,
                ),
            ),
        ),
    )


# What `_crossing` says, each relation led by its items' relation on its
# layers, then each of its rows as `Conflict.describe` says them, in um:
# 56 + 0 + 214 = 270 steps, 1.35 um, and 56 - 186 + 300 = 170, 0.85 um, and
# 1 + 0, 0.005 um.
_CROSSING = """\
no order can keep them apart: every relation contradicts the differences:
  col2 below bar on m1: these 3 can't all hold, as they add up to 0 >= 1.35 um:
    order completed: col2 below bar: col2 below bar on m1: a.y >= q.y + 0.28 um
    a: native m1 pin window upper y: a.y <= 0 um
    q: native m1 pin window lower y: q.y >= 1.07 um
  bar left of col1 on m1: these 3 can't all hold, as they add up to 0 >= 0.85 um:
    order completed: bar left of col1: bar left of col1 on m1: p.x >= b.x + 0.28 um
    p: native m1 pin window upper x: p.x <= 0.93 um
    b: native m1 pin window lower x: b.x >= 1.5 um
  col1 above bar on m1: these 2 can't all hold, as they add up to 0 >= 0.005 um:
    q at least 5 nm up: q.y >= 0.005 um
    q at most at 0: q.y <= 0 um
Change what these rows state, or the explicit path. No detour was chosen."""


class RuledOutTest(unittest.TestCase):
    def test_a_pair_ruled_out_says_each_relations_rows_for_the_advice(self) -> None:
        # What the proof lacks of the first pair, as without the pair ruled
        # out, but for its advice to add an order, which no order can
        # follow, which each relation's rows say in its place; the count
        # of the others after them all.
        for lacking, said in (
            (
                Unseparated("bar", "m1", "y", "col1", "m1", "x"),
                "bar (m1, y) and col1 (m1, x) lack a proven separation",
            ),
            (
                Corner("bar", "col1", "m1", "x", 120, "space", 230),
                "bar (m1, x) and col1 (m1, x): the net's metal meets itself "
                "corner to corner there 0.12 um apart, under m1's space of 0.23 "
                "um, which DRC finds as a space",
            ),
            (
                Unfilled("bar", "x", "col1", "x", "m1", 100, 140, False, None, 140),
                "bar (m1, x) and col1 (m1, x), which the proof takes as one "
                "conductor, face each other 0.1 um apart, under m1's space of "
                "0.14 um, and nothing fills the gap between them: no fill closes it",
            ),
        ):
            for others, more in ((0, ""), (2, " (2 more pairs lack one too)")):
                with self.subTest(lacking=type(lacking).__name__, others=others):
                    self.assertEqual(
                        failures.unproven(lacking, others, _crossing()),
                        f"{said}; {_CROSSING}{more}",
                    )
                    # Without it, the advice as ever.
                    self.assertEqual(
                        failures.unproven(lacking, others), f"{lacking}{more}"
                    )
                    self.assertTrue(str(lacking).startswith(f"{said}; {_AFTER}"))


class LocatedUnprovenTest(unittest.TestCase):
    def test_a_clients_locate_names_the_pair_and_the_ruled_out_rows(self) -> None:
        # The pair's two owners, each relation's items and its rows'
        # routing objects, each named as the client's `locate` says; the
        # record keeps its names.
        lacking = Unseparated("p", "m1", "y", "q", "m1", "x")
        row = Row((("q.y", 1),), 1, None, "far from q", ("q",))
        ruled = RuledOut(
            ("p", "q"),
            (
                Ruled(
                    SpatialOrder("bottom_to_top", ("p", "q"), layers=("m1",)),
                    Conflict((row,), 5, (1,), 1),
                ),
            ),
        )
        said = failures.unproven(lacking, 0, ruled, lambda n: f"{n} (here)")
        self.assertTrue(
            said.startswith("p (here) (m1, y) and q (here) (m1, x) lack a proven"),
            said,
        )
        self.assertIn("  p (here) below q (here) on m1: this one can't hold", said)
        self.assertIn("    far from q (here): q.y >= 0.005 um", said)
        self.assertEqual(lacking.first, "p")


def _ruled(*layers: tuple[str, ...]) -> RuledOut:
    """A pair p and q ruled out by its relations p below q and p left of q,
    on ``layers`` each, each by one row that needs 0 >= 1 step of 5 nm."""
    return RuledOut(
        ("p", "q"),
        tuple(
            Ruled(
                SpatialOrder(direction, ("p", "q"), layers=on),
                Conflict((Row((("q.y", 1),), 1, None, "far"),), 5, (1,), 1),
            )
            for direction, on in zip(("bottom_to_top", "left_to_right"), layers)
        ),
    )


def _relations(*leads: str) -> str:
    """What `_ruled` says of each relation, led by ``leads``."""
    return "".join(
        f"  {lead}: this one can't hold, as it needs 0 >= 0.005 um:\n"
        "    far: q.y >= 0.005 um\n"
        for lead in leads
    )


class LayersTest(unittest.TestCase):
    def test_no_order_can_keep_them_apart_only_where_each_relation_names_theirs(
        self,
    ) -> None:
        # The relations' rows rule each out on all the layers that it names
        # together. Every order that keeps apart two shapes of one layer
        # names that layer and holds what a relation of it alone holds; only
        # an order of every layer keeps apart shapes of two. So where each
        # relation names the shapes' layer alone, or of two layers names
        # every layer, no order can keep them apart; where one names more,
        # an order of the shapes' layer alone, or of every layer, holds
        # less, and the text says that it isn't ruled out, not that none
        # can: two vias' m2 pads, whose relations name m1, m2 and m3 (where
        # an order p below q on m2 alone draws, its pads 320 nm apart
        # against the 310 that m2 asks); one relation of them, the other of
        # m2 alone; relations of every layer for shapes of one; and for
        # shapes on m1 and via1, relations of every layer, then of m1 alone.
        settled = (
            "no order can keep them apart: every relation contradicts the "
            "differences:\n"
        )
        layered = (
            "no relation keeps them apart on all the layers that it names "
            "together: each contradicts the differences there:\n"
        )
        changes = "change what these rows state, or the explicit path."
        same = Unseparated("p", "m2", "x", "q", "m2", "y")
        across = Unseparated("p", "m1", "x", "q", "via1", "y")
        stacked = ("m1", "m2", "m3")
        for lacking, layers, head, leads, after in (
            (
                same,
                (("m2",), ("m2",)),
                settled,
                ("p below q on m2", "p left of q on m2"),
                f"C{changes[1:]}",
            ),
            (
                same,
                (stacked, stacked),
                layered,
                ("p below q on m1, m2, m3", "p left of q on m1, m2, m3"),
                f"An order of them on m2 alone isn't ruled out: state one, or {changes}",
            ),
            (
                same,
                (("m2",), stacked),
                layered,
                ("p below q on m2", "p left of q on m1, m2, m3"),
                f"An order of them on m2 alone isn't ruled out: state one, or {changes}",
            ),
            (
                same,
                ((), ()),
                layered,
                ("p below q", "p left of q"),
                f"An order of them on m2 alone isn't ruled out: state one, or {changes}",
            ),
            (
                across,
                ((), ()),
                settled,
                ("p below q", "p left of q"),
                f"C{changes[1:]}",
            ),
            (
                across,
                ((), ("m1",)),
                layered,
                ("p below q", "p left of q on m1"),
                f"An order of them on every layer isn't ruled out: state one, or "
                f"{changes}",
            ),
        ):
            with self.subTest(lacking=lacking.layers, layers=layers):
                self.assertEqual(
                    failures.unproven(lacking, 0, _ruled(*layers)),
                    f"{lacking.said}; {head}{_relations(*leads)}{after} No detour "
                    "was chosen.",
                )


class RoomTest(unittest.TestCase):
    def test_why_the_gaps_couldnt_be_determined(self) -> None:
        self.assertEqual(
            str(Undetermined(("p.y", "q.y"))),
            "its solve is unanchored: nothing anchors ['p.y', 'q.y']",
        )
        self.assertEqual(
            str(Undetermined()),
            "its least gaps depend on the metric solver's box: at them, some "
            "coordinates stand only beyond half of it, where nothing anchors them",
        )

    def test_why_the_room_couldnt_be_found(self) -> None:
        self.assertEqual(str(Unfound("no rows")), "no rows")
        self.assertEqual(str(Unfound("boom", "LayoutError")), "LayoutError: boom")


# What a solve's limit says of itself after its value: a work limit applies to
# each level of a solve and each query separately, and a conflict limit to each
# of a solve's searches, so that what the one that stopped there needs to
# finish is unknown.
_WORK_HOLDS = (
    ", which applies to each level of a solve and to each query separately, so "
    "that what the one that stopped there would need to finish is unknown"
)
_CONFLICT_HOLDS = (
    ", which CP-SAT applies to each search of a solve separately, so that what "
    "the one that stopped there would need to finish is unknown"
)

# What a solve's limit advises after it.
_ADVICE = (
    ": it proves nothing of the layouts that the routing states; state some of "
    "the lowering's open choices"
)


class WorkLimitTest(unittest.TestCase):
    def test_the_budget_says_what_each_kind_of_call_spent(self) -> None:
        # The decide pass's metric out of a build's budget, 110 units, after
        # two solves of 3.8 units and 515 clearance queries of 106.2, 110 in
        # all: the budget at its value, then each kind's calls and units, in
        # the record's order, the first naming the units, which are the
        # budget's, "of them".
        self.assertEqual(
            failures.work_limit(
                "decide",
                "",
                Limit("budget", 110.0),
                (Spent("solve", 2, 3.8), Spent("minimum", 515, 106.2)),
            ),
            "the decide pass's metric solve exceeded its budget of 110 of CP-SAT's "
            "deterministic units: its 2 solves spent 3.8 of them and its 515 "
            "clearance queries 106.2",
        )

    def test_a_pass_out_of_its_budget_that_left_nothing_open_says_so(self) -> None:
        # The single-cut pass's metric out of a budget of 1e-9 units, its
        # one solve having spent it, the pass having left nothing open: the
        # budget at the shortest decimal that reads back as it, and that.
        self.assertEqual(
            failures.work_limit(
                "single_cut",
                "",
                Limit("budget", 1e-9),
                (Spent("solve", 1, 2.0),),
                OpenChoices(),
            ),
            "the single-cut pass's metric solve exceeded its budget of "
            "0.000000001 of CP-SAT's deterministic units: its 1 solve spent 2 of "
            "them; to shrink the solve, draw a large layout as subcells; the pass "
            "left nothing open",
        )

    def test_each_kind_of_call_is_said_one_and_more(self) -> None:
        # Every kind, one call of the first two and more of the last two, so
        # that a word of one said of more, or of more of one, shows; the
        # four joined by commas and "and" before the last, in their order;
        # and units that halve, so that one kind's said of another shows.
        self.assertEqual(
            failures.work_limit(
                "room",
                "",
                Limit("budget", 2.0),
                (
                    Spent("solve", 1, 1.0),
                    Spent("minimum", 1, 0.5),
                    Spent("anchored", 2, 0.25),
                    Spent("narrow", 3, 0.125),
                ),
            ),
            "the room's metric solve exceeded its budget of 2 of CP-SAT's "
            "deterministic units: its 1 solve spent 1 of them, its 1 clearance "
            "query 0.5, its 2 checks of a point within half the box 0.25 and its 3 "
            "narrowings of a conflict 0.125",
        )

    def test_a_solves_limit_says_what_it_solved_and_to_state_choices(self) -> None:
        # A solve's work limit, a build's 10 units, of the draw pass's
        # tie-break for a, its one solve's 10 units said between the limit
        # and the advice; its conflict limit, a build's 100,000, which is
        # in no units, so that the calls' units are named as CP-SAT's; and
        # a record of no calls, which the lowering doesn't write but a
        # message can hold, its calls left unsaid.
        spent = (Spent("solve", 1, 10.0),)
        self.assertEqual(
            failures.work_limit(
                "draw", "the tie-break for a", Limit("work", 10.0), spent
            ),
            "the draw pass's metric solve of the tie-break for a reached its work "
            "limit, 10 of CP-SAT's deterministic units"
            + _WORK_HOLDS
            + " (in all, its 1 solve spent 10 of them)"
            + _ADVICE,
        )
        self.assertEqual(
            failures.work_limit(
                "single_cut",
                "the minimum of b - a",
                Limit("conflicts", 100_000),
                (Spent("minimum", 1, 2.5),),
            ),
            "the single-cut pass's metric solve of the minimum of b - a reached its "
            "conflict limit, 100000 conflicts"
            + _CONFLICT_HOLDS
            + " (in all, its 1 clearance query spent 2.5 of CP-SAT's "
            "deterministic units)" + _ADVICE,
        )
        self.assertEqual(
            failures.work_limit("draw", "the wire length", Limit("work", 10.0), ()),
            "the draw pass's metric solve of the wire length reached its work limit, "
            "10 of CP-SAT's deterministic units" + _WORK_HOLDS + _ADVICE,
        )
        self.assertEqual(
            failures.work_limit("decide", "", Limit("budget", 110.0), ()),
            "the decide pass's metric solve exceeded its budget of 110 of CP-SAT's "
            "deterministic units",
        )

    def test_each_pass_names_whose_metric_met_the_limit(self) -> None:
        for pass_, whose in (
            ("single_cut", "the single-cut pass's"),
            ("decide", "the decide pass's"),
            ("draw", "the draw pass's"),
            ("room", "the room's"),
        ):
            with self.subTest(pass_=pass_):
                self.assertEqual(
                    failures.work_limit(pass_, "", Limit("budget", 110.0), ()),
                    f"{whose} metric solve exceeded its budget of 110 of CP-SAT's "
                    "deterministic units",
                )

    def test_a_limit_is_named_at_its_value(self) -> None:
        # The shortest decimal that reads back as it, without an exponent: a
        # build's 10 and 110 as whole numbers, not Python's 10.0; a tool's
        # 1e-9 as 0.000000001, not Python's 1e-09; 0.1 as written, not as
        # the double's exact 0.1000000000000000055511151231257827; and 2.5e20
        # in full.
        for units, said in (
            (10.0, "10"),
            (110.0, "110"),
            (1e-9, "0.000000001"),
            (0.1, "0.1"),
            (2.5e20, "250000000000000000000"),
        ):
            with self.subTest(units=units):
                self.assertEqual(failures.exact(units), said)
                self.assertEqual(float(failures.exact(units)), units)

    def test_what_the_calls_spent_is_said_to_four_significant_digits(self) -> None:
        # The record holds the units exactly; the words round them to four
        # significant digits, without an exponent: 106.24 as 106.2, 5.6 as
        # it is, 0.000123456 as 0.0001235, 12345.6 as 12350, and 0 as 0.
        for units, said in (
            (106.24, "106.2"),
            (5.6, "5.6"),
            (0.000123456, "0.0001235"),
            (12345.6, "12350"),
            (0.0, "0"),
        ):
            with self.subTest(units=units):
                self.assertEqual(failures.rounded(units), said)

    def test_the_words_dont_depend_on_the_decimal_context(self) -> None:
        # A draw pass's work limit of 123.456789 units, nine figures, and its
        # one solve's 123.456789 units, said to four as 123.5, in a thread
        # whose decimal context holds six figures and traps an inexact or a
        # rounded result: the words are the same as in the default context,
        # where a writer that computed in the thread's context would say
        # 123.457, or raise decimal.Inexact.
        def said() -> str:
            return failures.work_limit(
                "draw",
                "the tie-break for a",
                Limit("work", 123.456789),
                (Spent("solve", 1, 123.456789),),
            )

        words = (
            "the draw pass's metric solve of the tie-break for a reached its work "
            "limit, 123.456789 of CP-SAT's deterministic units"
            + _WORK_HOLDS
            + " (in all, its 1 solve spent 123.5 of them)"
            + _ADVICE
        )
        self.assertEqual(said(), words)
        with decimal.localcontext() as context:
            context.prec = 6
            context.traps[decimal.Inexact] = True
            context.traps[decimal.Rounded] = True
            self.assertEqual(said(), words)

    def test_a_finite_amount_is_said_finite(self) -> None:
        # The largest float and the least: the largest's four figures,
        # 1.798e308, are past a float's range, so that a writer that read
        # them back as a float would say infinity; it is said in full, 1798
        # and 305 zeros, and its limit exactly, its 17 figures and 292
        # zeros. The least, which reads back from 5e-324, 323 zeros after the
        # point and a 5, holds 4.9406564584124654e-324, 4.941 to four
        # figures.
        largest = sys.float_info.max
        self.assertEqual(failures.rounded(largest), "1798" + "0" * 305)
        self.assertEqual(failures.exact(largest), "17976931348623157" + "0" * 292)
        self.assertEqual(float(failures.exact(largest)), largest)
        self.assertEqual(failures.exact(5e-324), "0." + "0" * 323 + "5")
        self.assertEqual(failures.rounded(5e-324), "0." + "0" * 323 + "4941")

    def test_a_conflict_limit_is_a_whole_number(self) -> None:
        # Its value is a count of conflicts, which the message holds as an
        # int64: a float is refused where the limit is made.
        with self.assertRaisesRegex(TypeError, "^a conflict limit of 1.5"):
            Limit("conflicts", 1.5)
        self.assertEqual(Limit("conflicts", 5000).value, 5000)


class LeftOpenTest(unittest.TestCase):
    def test_the_budget_says_what_its_pass_left_open_and_what_to_state(
        self,
    ) -> None:
        # The decide pass out of its budget, as `test_the_budget_says_what_
        # each_kind_of_call_spent`, its pass having left open 14 order
        # choices in five groups, given out of their order: a segment and a
        # row's metal, 1 pair; a segment and a row's rail, 3; two segments,
        # 5; a pin and a segment, 3, of more relations than the rail's; and
        # a via and a segment, 2. Sorted by their pairs, the most first,
        # keeping the record's order among as many: two segments (5), a
        # segment and a rail (3), a pin and a segment (3), then the via's (2)
        # and the metal's (1), which the words count together, 2 + 1 = 3 in
        # two groups; three choices of vias' cuts, two of them heuristic; and
        # one gap between rows. Then what to state to shrink the solve, which
        # leads: a via's cuts and a gap, the heuristic mode, subcells and an
        # order, in that order. Words that ordered the groups by their kinds, or
        # by their relations among as many pairs, put the pin's group before
        # the rail's; words that counted the other groups say 2 others; and
        # the pairs, which the record holds, aren't said.
        open_ = OpenChoices(
            rooms=("v1", "v2", "v3"),
            heuristic_rooms=2,
            order_kinds=(
                OrderKinds("segment", "metal", 1, 2),
                OrderKinds("segment", "rail", 3, 6),
                OrderKinds("segment", "segment", 5, 10),
                OrderKinds("pin", "segment", 3, 8),
                OrderKinds("via", "segment", 2, 4),
            ),
            pairs=(OpenPair(("wire", "m.left"), 2),),
            row_gaps=1,
        )
        shrinks = (
            "to shrink the solve, state each via's cuts and each gap between rows "
            'as a drawing that finished chose them, use `cut_choices("heuristic")`, '
            "draw a large layout as subcells or state an order between two items"
        )
        counts = (
            "the pass left open 14 order choices (5 between two segments, 3 "
            "between a segment and a row's rail, 3 between a pin and a segment "
            "and 3 between other items), 3 choices of vias' cuts (2 heuristic) "
            "and 1 gap between rows"
        )
        self.assertEqual(
            failures.work_limit(
                "decide",
                "",
                Limit("budget", 110.0),
                (Spent("solve", 2, 3.8), Spent("minimum", 515, 106.2)),
                open_,
            ),
            "the decide pass's metric solve exceeded its budget of 110 of CP-SAT's "
            "deterministic units: its 2 solves spent 3.8 of them and its 515 "
            "clearance queries 106.2; " + shrinks + "; " + counts,
        )
        self.assertEqual(
            failures.work_limit(
                "decide", "the cell's extent", Limit("work", 10.0), (), open_
            ),
            "the decide pass's metric solve of the cell's extent reached its work "
            "limit, 10 of CP-SAT's deterministic units"
            + _WORK_HOLDS
            + ": it proves nothing of the layouts that the routing states; "
            + shrinks
            + "; "
            + counts,
        )

    def test_the_single_cut_pass_isnt_advised_cuts_or_gaps(self) -> None:
        # The single-cut pass draws every via with one cut and frees every
        # gap, stated or not, so that stating cuts or gaps leaves its solve
        # as it is: of what it left open, only an order and subcells shrink
        # it, for a solve's limit and for the budget alike; the counts stay.
        open_ = OpenChoices(
            rooms=("v1",),
            order_kinds=(OrderKinds("via", "via", 2, 4),),
            row_gaps=3,
        )
        said = (
            "to shrink the solve, draw a large layout as subcells or state an "
            "order between two items; the pass left open 2 order choices (2 "
            "between two vias), 1 choice of a via's cuts and 3 gaps between rows"
        )
        self.assertEqual(
            failures.work_limit(
                "single_cut", "the cell's extent", Limit("work", 10.0), (), open_
            ),
            "the single-cut pass's metric solve of the cell's extent reached its "
            "work limit, 10 of CP-SAT's deterministic units"
            + _WORK_HOLDS
            + ": it proves nothing of the layouts that the routing states; "
            + said,
        )
        self.assertEqual(
            failures.work_limit(
                "single_cut",
                "",
                Limit("budget", 110.0),
                (Spent("solve", 1, 2.0),),
                open_,
            ),
            "the single-cut pass's metric solve exceeded its budget of 110 of "
            "CP-SAT's deterministic units: its 1 solve spent 2 of them; " + said,
        )

    def test_a_solves_limit_states_what_its_pass_left_open_in_its_advices_place(
        self,
    ) -> None:
        # The draw pass's solve of the wire length at its work limit, its
        # pass having left open a pad's side and two places by a matched
        # group's gates: what shrinks the solve, then what it left open, one
        # of each said as one, in the place of the advice to state some of
        # the open choices. A pad's side adds an order, which settles it; the
        # places say nothing, which no statement settles. A frame's gap is
        # stated as a drawing chose it, while the frame clearances and the
        # latch-up steps, which no statement settles, and nothing open,
        # leave subcells alone to shrink it. Nothing is said of a heuristic
        # mode where no room is open.
        head = (
            "the draw pass's metric solve of the wire length reached its work "
            "limit, 10 of CP-SAT's deterministic units"
            + _WORK_HOLDS
            + " (in all, its 1 solve spent 10 of them): it proves nothing of "
            "the layouts that the routing states; to shrink the solve, "
        )
        for open_, said in (
            (
                OpenChoices(pad_sides=1, same_metal=2),
                "draw a large layout as subcells or state an order between two "
                "items; the pass left open 1 pad's side of a shape and 2 places "
                "by matched groups' gates",
            ),
            (
                OpenChoices(frame_sides=2, latch_up_steps=1, frame_gaps=1),
                "state each gap between frames as a drawing that finished chose "
                "them or draw a large layout as subcells; the pass left open 1 "
                "gap between frames, 2 frame clearance choices and 1 latch-up "
                "step choice",
            ),
            (
                OpenChoices(frame_sides=1, latch_up_steps=2),
                "draw a large layout as subcells; the pass left open 1 frame "
                "clearance choice and 2 latch-up step choices",
            ),
            (
                OpenChoices(),
                "draw a large layout as subcells; the pass left nothing open",
            ),
        ):
            with self.subTest(said=said):
                self.assertEqual(
                    failures.work_limit(
                        "draw",
                        "the wire length",
                        Limit("work", 10.0),
                        (Spent("solve", 1, 10.0),),
                        open_,
                    ),
                    head + said,
                )

    def test_each_kind_and_each_count_is_said_one_and_more(self) -> None:
        # A group of two items of one kind, of each kind, so that a kind's
        # words said of another shows; one pair and then two of one kind and
        # another, one and more of each count, so that one's words said of
        # more, or more's of one, shows.
        two = {
            "pin": "two pins",
            "junction": "two junctions",
            "via": "two vias",
            "boundary": "two boundaries",
            "segment": "two segments",
            "bound": "two rows' bounds",
            "rail": "two rows' rails",
            "metal": "two rows' metals",
            "support": "two contacts' supports",
            "object": "two placed objects",
        }
        self.assertEqual(KINDS, tuple(two))
        for kind in KINDS:
            with self.subTest(kind=kind):
                self.assertEqual(
                    failures.left_open(
                        OpenChoices(order_kinds=(OrderKinds(kind, kind, 1, 2),))
                    ),
                    f"the pass left open 1 order choice (1 between {two[kind]})",
                )
        self.assertEqual(
            failures.left_open(
                OpenChoices(
                    rooms=("v",),
                    order_kinds=(OrderKinds("bound", "support", 2, 4),),
                    frame_gaps=2,
                    row_gaps=2,
                    pad_sides=2,
                    frame_sides=2,
                    same_metal=1,
                    latch_up_steps=2,
                )
            ),
            "the pass left open 2 order choices (2 between a row's bound and a "
            "contact's support), 1 choice of a via's cuts, 2 gaps between rows, 2 "
            "gaps between frames, 2 pads' sides of shapes, 2 frame clearance "
            "choices, 1 place by a matched group's gates and 2 latch-up step "
            "choices",
        )


if __name__ == "__main__":
    unittest.main()
