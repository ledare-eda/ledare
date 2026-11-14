"""Tests the texts of the lowering's failures (`failures`), each rendered
from what the failure holds, word for word as the passes composed them
before: a constraint that can't hold with no conflict, by its kind and its
constraint's reason; a conflict's lead; what the proof lacks between two
shapes, its first pair and the count of the others; and why a room's gaps
couldn't be determined or its room found."""

from __future__ import annotations

import unittest

from ic.ledare.layout.routing.lowering import failures
from ic.ledare.layout.routing.lowering.failures import (
    Corner,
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


if __name__ == "__main__":
    unittest.main()
