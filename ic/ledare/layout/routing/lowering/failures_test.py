"""Tests the texts of the lowering's failures (`failures`), each rendered
from what the failure holds, word for word as the passes composed them
before: a constraint that can't hold with no conflict, by its kind and its
constraint's reason; a conflict's lead; what the proof lacks between two
shapes, its first pair and the count of the others; and why a room's gaps
couldn't be determined or its room found. And a work limit's, of its
record: its pass, the limit at its value, what it solved and what each
kind of the metric's calls spent."""

from __future__ import annotations

import decimal
import sys
import unittest

from ic.ledare.layout.routing.lowering import failures
from ic.ledare.layout.routing.lowering.failures import (
    Corner,
    Limit,
    Spent,
    Undetermined,
    Unfilled,
    Unfound,
    Unseparated,
)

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
            "limit, 10 of CP-SAT's deterministic units (its 1 solve spent 10 of "
            "them)" + _ADVICE,
        )
        self.assertEqual(
            failures.work_limit(
                "single_cut",
                "the minimum of b - a",
                Limit("conflicts", 100_000),
                (Spent("minimum", 1, 2.5),),
            ),
            "the single-cut pass's metric solve of the minimum of b - a reached its "
            "conflict limit, 100000 conflicts (its 1 clearance query spent 2.5 of "
            "CP-SAT's deterministic units)" + _ADVICE,
        )
        self.assertEqual(
            failures.work_limit("draw", "the wire length", Limit("work", 10.0), ()),
            "the draw pass's metric solve of the wire length reached its work limit, "
            "10 of CP-SAT's deterministic units" + _ADVICE,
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
            "limit, 123.456789 of CP-SAT's deterministic units (its 1 solve spent "
            "123.5 of them)" + _ADVICE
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


if __name__ == "__main__":
    unittest.main()
