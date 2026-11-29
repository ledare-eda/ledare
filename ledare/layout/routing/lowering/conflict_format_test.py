# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Conflict text from direct records, independent of constraint solving."""

import unittest

from ledare.layout.routing.lowering.metric import (
    BINARY,
    CHOICE,
    Conflict,
    ConstraintError,
    Row,
    _relation,
)


class ConflictFormatTest(unittest.TestCase):
    def test_a_cycle_lists_its_relations_and_locates_only_named_objects(self) -> None:
        # Grid units: a>=2, b-a>=4, c-b>=1, -c>=-6 sum to 1.
        rows = (
            Row((("a", 1),), 2, None, "a after the origin", ("a",)),
            Row((("b", 1), ("a", -1)), 4, None, "b after a", ("b", "a")),
            Row((("c", 1), ("b", -1)), 1, None, "c after b", ("c", "b")),
            Row((("c", -1),), -6, None, "c before 30", ("c",)),
        )
        error = ConstraintError.of(Conflict(rows, 5, (1, 1, 1, 1), 8))
        self.assertEqual(
            str(error),
            "contradictory geometry constraints: these 4 can't all hold, as "
            "they add up to 0 >= 0.005 um:\n"
            "  a after the origin: a >= 0.01 um\n"
            "  b after a: b >= a + 0.02 um\n"
            "  c after b: c >= b + 0.005 um\n"
            "  c before 30: c <= 0.03 um",
        )
        located = error.located(lambda name: f"{name} (L1C{ord(name) - 96})")
        self.assertIn("  a (L1C1) after the origin: a >= 0.01 um\n", str(located))
        self.assertIn("  b (L1C2) after a (L1C1): b >= a + 0.02 um\n", str(located))

    def test_a_name_in_a_quoted_statement_keeps_its_words(self) -> None:
        # A name that a quote opens, an argument of a statement that the
        # reason quotes, as written; one before a possessive's 's located.
        reason = "v's end pad, which no_end_pads('n', at='v', why=...) would release"
        row = Row((("v.y", 1),), 2, None, reason, ("v",))
        error = ConstraintError.of(Conflict((row,), 5, (1,), 1))
        located = str(error.located(lambda name: f"{name} (L1C1)"))
        self.assertIn(
            "v (L1C1)'s end pad, which no_end_pads('n', at='v', why=...) would release",
            located,
        )

    def test_an_alignment_is_written_as_one_equality(self) -> None:
        rows = (
            Row((("pin", 1),), 10, None, "pin window lower x"),
            Row((("via", 1), ("pin", -1)), 0, 0, "escape: up alignment"),
            Row((("via", -1),), -8, None, "order: escape left of row"),
        )
        # 10+0-8 = 2 nm; equality is printed once, whatever its sign.
        text = Conflict(rows, 1, (1, 1, 1), 4).describe()
        self.assertIn("0 >= 0.002 um", text)
        self.assertIn("  escape: up alignment: via = pin\n", text)

    def test_an_odd_grid_conflict_names_the_grid_and_all_three_equalities(self) -> None:
        rows = (
            Row((("a", 1),), 0, 0, "a at 0"),
            Row((("a", 1), ("b", 1), ("m", -2)), 0, 0, "a and b about m"),
            Row((("b", 1),), 1, 1, "b at 5"),
        )
        self.assertEqual(
            Conflict(rows, 5, None, 6, off_grid=True).describe(),
            "contradictory geometry constraints: these 3 can't all hold on the "
            "5 nm grid, though they could off it:\n"
            "  a at 0: a = 0 um\n"
            "  a and b about m: a + b - 2 m = 0 um\n"
            "  b at 5: b = 0.005 um",
        )

    def test_signed_factors_write_their_magnitudes_and_the_equality(self) -> None:
        rows = (
            Row((("a", 1),), 10, None, "a past 50"),
            Row((("b", 1), ("a", -1)), 10, None, "b past a"),
            Row((("a", 1), ("b", 1)), 20, 20, "a and b about 50"),
        )
        # 2*10+10-20 = 10 grid steps, 50 nm. The factor -1
        # uses the equality's upper bound and is displayed as "1 x".
        self.assertEqual(
            Conflict(rows, 5, (2, 1, -1), 3).describe(),
            "contradictory geometry constraints: these 3 can't all hold, as they "
            "add up to 0 >= 0.05 um, each taken as many times as its number:\n"
            "  2 x a past 50: a >= 0.05 um\n"
            "  1 x b past a: b >= a + 0.05 um\n"
            "  1 x a and b about 50: a + b = 0.1 um",
        )

    def test_a_box_bound_is_named_beside_the_excess_it_proves(self) -> None:
        # (BOX+1)-BOX = 1 nm. The formatter only reads the two records.
        box = 1 << 31
        rows = (
            Row((("x", 1),), box + 1, None, "x past the box"),
            Row(
                (("x", 1),),
                -box,
                box,
                "the box that the metric solver's coordinates stand in",
            ),
        )
        self.assertEqual(
            Conflict(rows, 1, (1, -1), 1).describe(),
            "contradictory geometry constraints: these 2 can't all hold, as they "
            "add up to 0 >= 0.001 um:\n"
            "  x past the box: x >= 2147483.649 um\n"
            "  the box that the metric solver's coordinates stand in: x <= 2147483.648 um",
        )

    def test_one_row_reads_as_one(self) -> None:
        conflict = Conflict((Row((), 1, None, "the origin past 5"),), 5, (1,), 3)
        self.assertEqual(
            conflict.describe().split("\n")[0],
            "contradictory geometry constraints: this one can't hold, as it "
            "needs 0 >= 0.005 um:",
        )

    def test_a_complete_35_row_conflict_is_listed_without_truncation(self) -> None:
        rows = (Row((("v0", 1),), 1, None, "v0 past 1"),)
        rows += tuple(
            Row(((f"v{i + 1}", 1), (f"v{i}", -1)), 1, None, f"v{i + 1} past v{i}")
            for i in range(33)
        )
        rows += (Row((("v33", -1),), -10, None, "v33 before 10"),)
        lines = Conflict(rows, 1, (1,) * 35, 35).describe().split("\n")
        # Every necessary row is shown: 35 rows and one heading.
        self.assertEqual(len(lines), 36)
        self.assertEqual(lines[-1], "  v33 before 10: v33 <= 0.01 um")

    def test_a_one_sided_row_is_written_as_an_inequality(self) -> None:
        rows = (
            Row((("a", 1),), 10, None, "a past 10"),
            Row((("b", 1), ("a", -1)), 0, None, "b past a"),
            Row((("b", -1),), -5, None, "b before 5"),
        )
        self.assertIn(
            "  b past a: b >= a\n", Conflict(rows, 1, (1, 1, 1), 4).describe()
        )

    def test_a_subtracted_equality_is_written_once_with_its_magnitude(self) -> None:
        rows = (
            Row((("a", 1),), 0, 0, "a at the origin"),
            Row((("a", 1), ("b", -1)), 0, None, "a past b"),
            Row((("a", 1), ("b", 1)), 40, 40, "a and b about 20"),
        )
        # -2a+(a-b)+(a+b) cancels every variable and needs 40 nm.
        self.assertEqual(
            Conflict(rows, 1, (-2, 1, 1), 5).describe(),
            "contradictory geometry constraints: these 3 can't all hold, as they "
            "add up to 0 >= 0.04 um, each taken as many times as its number:\n"
            "  2 x a at the origin: a = 0 um\n"
            "  1 x a past b: a >= b\n"
            "  1 x a and b about 20: a + b = 0.04 um",
        )

    def test_an_unfinished_narrowing_truncates_its_rows_and_explains_why(self) -> None:
        rows = (
            Row((("a", 1),), 10, None, "a past 10"),
            Row((("a", 1), ("b", 1)), 0, 0, "a and b about 0"),
            Row((("b", 1),), 0, None, "b past 0"),
        )
        rows += tuple(
            Row(((f"x{i}", 1), (f"x{i + 1}", -1)), 0, None, f"x{i} past x{i + 1}")
            for i in range(40)
        )
        conflict = Conflict(
            rows, 5, None, 44, stopped="the metric solve's budget ran out"
        )
        lines = conflict.describe().split("\n")
        self.assertEqual(
            lines[0],
            "contradictory geometry constraints: the metric solve's budget ran out "
            "while narrowing them down: these 43 of its 44 can't all hold, but not "
            "all of them may be needed:",
        )
        self.assertEqual(
            lines[1:4],
            [
                "  a past 10: a >= 0.05 um",
                "  a and b about 0: a + b = 0 um",
                "  b past 0: b >= 0 um",
            ],
        )
        # The display limit is 30 rows: 43-30=13 omitted, with a
        # heading and one omission line giving 32 lines in all.
        self.assertEqual(lines[-1], "  and 13 more")
        self.assertEqual(len(lines), 32)

    def test_a_choice_conflict_writes_options_instead_of_grid_wording(self) -> None:
        rows = (
            Row((("x", 1),), -20, None, "x from low"),
            Row((("x", -1),), -20, None, "x up to high"),
            Row((("x", -1), ("$choice.gate.0", -2000)), -1950, None, "left of gate"),
            Row((("x", 1), ("$choice.gate.1", -2000)), -1950, None, "right of gate"),
            Row((("$choice.gate.0", 1), ("$choice.gate.1", 1)), 1, None, "off gate"),
        )
        # Setting either option to 1 removes its big-M term: x<=-50
        # or x>=50 grid steps, hence +/-0.25 um on the 5 nm grid.
        text = Conflict(rows, 5, None, 5, chooses=True).describe()
        self.assertIn("whichever of its options each choice among them takes", text)
        self.assertIn("x <= -0.25 um (option 1)", text)
        self.assertIn("x >= 0.25 um (option 2)", text)
        self.assertIn("one of its options 1 to 2 holds", text)
        self.assertNotIn("could off it", text)

    def test_an_unclassified_conflict_claims_neither_a_sum_nor_the_grid(self) -> None:
        # No classification is supplied: the formatter must not infer
        # either one from the rows when exact elimination gave up.
        rows = (Row((("x", 2),), 1, 1, "x a half"),)
        text = Conflict(rows, 1, None, 1).describe()
        self.assertEqual(
            text.split("\n")[0],
            "contradictory geometry constraints: this one can't hold:",
        )

    def test_a_report_shows_rows_of_binaries_that_arent_options_whole(
        self,
    ) -> None:
        # A choice's option shows the relation that it states there; a row
        # of other binaries shows both bounds, each binary a term, as a
        # length where its bounds are, as it is in a row of another unit,
        # and a row of binaries alone as a count.
        rows_and_texts = (
            (
                Row((("x", 1), (f"{CHOICE}k.1", -10)), -6, None, "option"),
                "x >= 0.02 um (option 2)",
            ),
            (
                Row((("p", 1), (f"{BINARY}0.1.2", -4)), 0, None, "place"),
                f"p - 0.02 um {BINARY}0.1.2 >= 0 um",
            ),
            (
                Row(
                    (("p", 1), ("q", -1), (f"{BINARY}b", 21)),
                    -85,
                    -69,
                    "shares",
                    unit="in 0.16 um2",
                ),
                f"-85 <= p - q + 21 {BINARY}b <= -69 (in 0.16 um2)",
            ),
            (
                Row(((f"{BINARY}a", 1), (f"{BINARY}b", 1)), 1, 1, "one"),
                f"{BINARY}a + {BINARY}b = 1",
            ),
        )
        for row, text in rows_and_texts:
            with self.subTest(row=row.reason):
                self.assertEqual(_relation(row, 0, 5), text)


if __name__ == "__main__":
    unittest.main()
