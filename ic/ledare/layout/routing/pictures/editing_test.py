"""Editing a picture's positions without changing what it says."""

import textwrap
import unittest

from ic.ledare.layout.routing.pictures import PictureError, editing, parse
from ic.ledare.layout.routing.pictures.editing import (
    delete_columns,
    delete_lines,
    edited,
    insert_columns,
    insert_lines,
    move_column,
    swap_columns,
)

PICTURE = parse(
    """
                  A
top  [ x.sd ^ ----*      ]  # a row
                  |
      y.sd v -----+---*
                  |   |
                  *-3-*
bot  [ ===== vss ======= ]
"""
).formatted()

MIRROR = parse(
    """
mirror [ vss.sd v @vss        iin.sd+g @iin        ]
           iout.sd v --------@iout-------- iout.sd v
ground [==================== vss ====================]
"""
).formatted()


def lines(text: str) -> list[str]:
    return text.splitlines()


def kept(text: str) -> str:
    return parse(text).formatted()


# A via landing on a tap's rail, A, and a column across it, B.
RAILED = """
          A   B
x         *   |
          |   |
r   [=====*===|=== vss ==]
              |
"""

# Two columns side by side across a rail, B and an unnamed one.
TWIN = """
          A   B
x         *   ||
          |   ||
r   [=====*===||== vss ==]
              ||
"""

# B's via lands on the rail's right end, and an unnamed column stands
# beside it, not across the rail.
ENDED = """
              A   B
x             *   *|
              |   ||
r   [== vss ==*===*|    ]
                  ||
"""

# B's via lands on the rail taken on beyond its row's right bracket.
BEYOND_RAIL = """
          A           B
x         *           *
          |           |
r   [=====*= vss =]===*
"""

# Edge arrows: A's column goes on to the top edge, B's to the bottom edge,
# and the run from B's via to the right edge.
ARROWS = """
          A   B
          ↑
          |
x         *   *----→
              |
              ↓
"""

# Two output columns, as in the mirror bank: each row's feed ends at its own
# net's column, outd's feed crossing outc's column, and a port beside each.
OUTPUTS = """
            C  D
c   @c -----*  |
            |  |
d   @d -----+--*
            |  |
            |@ |@
"""


class InsertColumnsTest(unittest.TestCase):
    def test_runs_and_rails_across_the_boundary_grow(self) -> None:
        edited = insert_columns(PICTURE, "A", 2)
        self.assertEqual(
            edited,
            textwrap.dedent(
                """\
                                    A
                top  [  x.sd↑ ━━━━━━•      ]  # a row
                                    ║
                       y.sd↓ ━━━━━━━║━━━•
                                    ║   ║
                                    ╚═══╝
                bot  [ ───── vss ───────── ]
                """
            ),
        )

    def test_a_label_keeps_what_it_touches(self) -> None:
        # Columns inserted in a label, or between it and its run, go in
        # before the label, which moves with its run.
        for column in (10, 14, 15):
            with self.subTest(column=column):
                edited = lines(insert_columns(PICTURE, column, 3))
                self.assertEqual(edited[1], "top  [     x.sd↑ ━━━━•      ]  # a row")

    def test_a_rail_grows_through_a_column_across_it(self) -> None:
        # As up to a via landing on it, on either side of the column.
        before_b = """
                      A    B
            x         *    |
                      |    |
            r   [=====*====|=== vss ==]
                           |
            """
        after_b = """
                      A   B
            x         *   |
                      |   |
            r   [=====*===|==== vss ==]
                          |
            """
        self.assertEqual(insert_columns(RAILED, "B"), kept(before_b))
        self.assertEqual(insert_columns(RAILED, 16), kept(after_b))

    def test_a_rail_grows_between_two_columns_on_it(self) -> None:
        # The rail shows on both sides of a column across it.
        apart = """
                      A   B
            x         *   | |
                      |   | |
            r   [=====*===|=|== vss ==]
                          | |
            """
        self.assertEqual(insert_columns(TWIN, 16), kept(apart))
        # Between a via landing on the rail and a column across it, the
        # rail would land the via on its other side too, and a gap would
        # end the rail at the column: either says something else.
        beside = """
                      A
            x         *|
                      ||
            r   [=====*|=== vss ==]
                       |
            """
        with self.assertRaisesRegex(PictureError, r"\(where vias land on rails\)"):
            insert_columns(beside, 12)

    def test_a_rail_grows_to_a_via_at_its_end_and_no_further(self) -> None:
        # Up to the via landing on its end, the rail grows.
        grown = """
                          A    B
            x             *    *|
                          |    ||
            r   [== vss ==*====*|    ]
                               ||
            """
        self.assertEqual(insert_columns(ENDED, 19), kept(grown))
        # Past it, or past the rail's last cell, a column isn't on the rail:
        # a column inserted before it is blank there.
        spaced = """
                          A   B
            x             *   * |
                          |   | |
            r   [== vss ==*===* |    ]
                              | |
            """
        self.assertEqual(insert_columns(ENDED, 20), kept(spaced))
        beside = """
                          A
            x             *   |
                          |   |
            r   [== vss ==*===|]
                              |
            """
        apart = """
                          A
            x             *    |
                          |    |
            r   [== vss ==*=== |]
                               |
            """
        self.assertEqual(insert_columns(beside, 19), kept(apart))

    def test_a_rail_grows_across_its_rows_bracket_where_it_goes_on_beyond(
        self,
    ) -> None:
        # Outside the bracket or within it, the rail grows beside the
        # bracket, as beside a column across it.
        outside = """
                      A            B
            x         *            *
                      |            |
            r   [=====*= vss =]====*
            """
        within = """
                      A            B
            x         *            *
                      |            |
            r   [=====*= vss ==]===*
            """
        self.assertEqual(insert_columns(BEYOND_RAIL, 20), kept(outside))
        self.assertEqual(insert_columns(BEYOND_RAIL, 19), kept(within))
        # Between a via at the rail's end within the bracket and the
        # bracket, the rail would land the via on its other side too, and a
        # gap would end the rail at the via: either says something else.
        ended = """
                        B   C
            x           *   *
                        |   |
            r   [= vss =*]==*
            """
        with self.assertRaisesRegex(PictureError, r"\(where vias land on rails\)"):
            insert_columns(ended, 14)

    def test_a_rails_name_stays_beside_it(self) -> None:
        edited = lines(insert_columns(PICTURE, 15, 2))
        self.assertIn("───── vss ───", edited[-1])

    def test_inserting_never_changes_what_a_picture_says(self) -> None:
        # Every column either takes an insertion or refuses it.
        width = max(len(line) for line in lines(PICTURE))
        taken = 0
        for column in range(7, width + 2):
            try:
                edited = insert_columns(PICTURE, column, 1)
            except PictureError:
                continue
            taken += 1
            self.assertEqual(parse(edited).formatted(), edited)
        self.assertGreater(taken, width - 10)


class AcrossLinesTest(unittest.TestCase):
    # Each line keeps its own label clear of the boundary: the upper slides
    # left with its via, the lower stays over its column. With the columns
    # in its label, the upper label would pass the lower one, and the two
    # would hand out their bundle's contacts the other way round.
    TWO_LABELS = "r [  x.sd↑ •      ]\n  [   • x.sd↑     ]\n      ║\nx     •\n"

    def test_a_bundles_labels_keep_their_order(self) -> None:
        with self.assertRaisesRegex(PictureError, "would change what"):
            insert_columns(self.TWO_LABELS, 11, 6)
        edited = lines(insert_columns(self.TWO_LABELS, 5, 6))
        self.assertLess(edited[0].index("x.sd"), edited[1].index("x.sd"))

    def test_labels_in_one_column_keep_their_order(self) -> None:
        # The upper label comes first, being on the earlier line: the
        # columns inserted before it would put it after the lower one.
        tied = "r [  x.sd↑ •     ]\n  [• x.sd↑       ]\n   ║\nx  •\n"
        with self.assertRaisesRegex(PictureError, "would change what"):
            insert_columns(tied, 7, 2)


class KeptFormTest(unittest.TestCase):
    def test_an_edit_works_on_the_kept_form(self) -> None:
        # An edit formats the picture first, so that the text it checks is
        # the text it returns.
        written = "x [ a.sd ^ --*   ]\n             |\ny [ b.sd v --*   ]\n"
        kept = parse(written).formatted()
        for operation, at in (("insert_columns", 15), ("insert_lines", 2)):
            with self.subTest(operation):
                edit = edited(operation, written, at)
                self.assertEqual(edit.text, edited(operation, kept, at).text)
                self.assertEqual(parse(edit.text).formatted(), edit.text)

    def test_it_returns_only_the_kept_form(self) -> None:
        # What an edit returns is what it checked: an edited text that the
        # formatter would draw otherwise, as with an ASCII crossing, is
        # refused although it says the same.
        picture = parse(OUTPUTS)
        self.assertIn("+", OUTPUTS)
        with self.assertRaisesRegex(
            PictureError, r"\(the formatter would draw it otherwise\)"
        ):
            editing._checked(
                picture, editing._Text.of(OUTPUTS, picture), lambda c: c, "m2", "m3"
            )

    def test_the_headers_comment_stays(self) -> None:
        headed = RAILED.replace("A   B\n", "A   B  # the taps\n", 1)
        for operation, at, to in (
            ("insert_columns", 13, None),
            ("delete_columns", 13, None),
            ("insert_lines", 2, None),
            ("move_column", "B", 13),
            ("swap_columns", "A", "B"),
        ):
            with self.subTest(operation):
                edit = edited(operation, headed, at, to=to)
                self.assertEqual(lines(edit.text)[0].split("  ")[-1], "# the taps")


class ArrowsTest(unittest.TestCase):
    def test_an_edit_keeps_its_arrows(self) -> None:
        # Columns inserted beside an arrow's column move it, and those
        # inserted before an arrow that ends a run grow the run; a line
        # inserted above the bottom edge grows the columns that reach it.
        wider = """
                      A    B
                      ↑
                      |
            x         *    *----→
                           |
                           ↓
            """
        longer = """
                      A   B
                      ↑
                      |
            x         *   *-----→
                          |
                          ↓
            """
        taller = """
                      A   B
                      ↑
                      |
            x         *   *----→
                          |
                          |
                          ↓
            """
        self.assertEqual(insert_columns(ARROWS, 12), kept(wider))
        self.assertEqual(insert_columns(ARROWS, 20), kept(longer))
        self.assertEqual(insert_lines(ARROWS, 5), kept(taller))

    def test_an_edit_that_would_lose_an_arrow_is_refused(self) -> None:
        with self.assertRaisesRegex(
            PictureError,
            r"^line 1, column 11: ↑ ends its run at the picture's top edge; "
            "insert lines below it",
        ):
            insert_lines(ARROWS, 1)
        with self.assertRaisesRegex(PictureError, "would change what"):
            delete_lines(ARROWS, 5)

    def test_the_meaning_check_counts_arrows(self) -> None:
        # Drawn as a plain run end at the edge, the column says something
        # else: it ends there, where the arrow took it on to the cell's edge.
        picture = parse(ARROWS)
        plain = editing._Text.of(picture.formatted().replace("↑", "║"), picture)
        with self.assertRaisesRegex(
            PictureError, r"\(the arrows that end runs at the picture's edge\)"
        ):
            editing._checked(picture, plain, lambda cell: cell, "m2", "m3")

    def test_an_arrow_goes_with_its_column(self) -> None:
        # A's ↑, and B's ↓, where the run from B's via, stretched, keeps
        # its →.
        moved_a = """
                       A  B
                       ↑
                       |
            x          *  *----→
                          |
                          ↓
            """
        moved_b = """
                      A B
                      ↑
                      |
            x         * *------→
                        |
                        ↓
            """
        self.assertEqual(move_column(ARROWS, "A", 13), kept(moved_a))
        self.assertEqual(move_column(ARROWS, "B", 13), kept(moved_b))

    def test_arrows_go_with_swapped_columns(self) -> None:
        edged = """
                      A   B
                      ↑   |
                      |   |
            x         *   *
                          |
                          ↓
            """
        swapped = """
                      B   A
                      |   ↑
                      |   |
            x         *   *
                      |
                      ↓
            """
        self.assertEqual(swap_columns(edged, "A", "B"), kept(swapped))

    def test_a_move_that_takes_an_arrow_off_the_edge_is_refused(self) -> None:
        with self.assertRaisesRegex(
            PictureError, "→ isn't on the picture's rightmost column"
        ):
            move_column(ARROWS, "A", 22)


class DeleteColumnsTest(unittest.TestCase):
    def test_deleting_what_inserting_added_restores_the_picture(self) -> None:
        edited = insert_columns(PICTURE, "A", 2)
        self.assertEqual(delete_columns(edited, 19, 2), PICTURE)

    def test_a_rail_shortens_beside_a_column_across_it(self) -> None:
        # Between a via landing on the rail and a column across it, or
        # beyond the column: the rail's ends are where it meets neither.
        shorter = """
                      A  B
            x         *  |
                      |  |
            r   [=====*==|=== vss ==]
                         |
            """
        beyond = """
                      A   B
            x         *   |
                      |   |
            r   [=====*===|== vss ==]
                          |
            """
        self.assertEqual(delete_columns(RAILED, 13), kept(shorter))
        self.assertEqual(delete_columns(RAILED, 16), kept(beyond))

    def test_a_via_or_a_label_isnt_deleted(self) -> None:
        for column in ("A", 9, 23):
            with self.subTest(column=column), self.assertRaises(PictureError):
                delete_columns(PICTURE, column, 1)


class LinesTest(unittest.TestCase):
    def test_a_line_inside_a_band_continues_it(self) -> None:
        band = "x [ a.sd ^ --*   ]\n  [          |   ]\n             |\ny [ b.sd v --*   ]\n"
        edited = lines(insert_lines(band, 2))
        self.assertEqual(edited[1], "  [          ║   ]")
        self.assertEqual(
            lines(delete_lines("\n".join(edited) + "\n", 2)),
            lines(parse(band).formatted()),
        )

    def test_a_line_between_rows_is_a_channel_line(self) -> None:
        edited = lines(insert_lines(PICTURE, 2, 2))
        self.assertEqual(
            edited[2:5],
            ["                  ║", "                  ║", "                  ║"],
        )
        self.assertEqual(delete_lines("\n".join(edited) + "\n", 2, 2), PICTURE)

    def test_a_line_with_a_label_isnt_deleted(self) -> None:
        with self.assertRaises(PictureError):
            delete_lines(PICTURE, 3)


class MeaningTest(unittest.TestCase):
    # Each edit leaves a picture that reads, but says something else: only
    # the comparison of what the two pictures say refuses it.
    def test_a_line_of_labels_isnt_deleted(self) -> None:
        with self.assertRaisesRegex(PictureError, "would change what"):
            delete_lines(MIRROR, 2)

    def test_a_column_through_labels_isnt_deleted(self) -> None:
        # iout.sd would read out.sd, and vss.sd vs.sd.
        with self.assertRaisesRegex(PictureError, "would change what"):
            delete_columns(MIRROR, 13)

    def test_a_gap_in_a_rail_beside_a_column_is_an_end(self) -> None:
        # A rail shows on both sides of a column across it: one that stops
        # short of the next column has an end there.
        picture = parse(TWIN)
        gap = editing._Text.of(TWIN.replace("||", "| |"), picture)

        def move(cell: tuple[int, int]) -> tuple[int, int]:
            return (cell[0], cell[1] + 1 if cell[1] >= 15 else cell[1])

        with self.assertRaisesRegex(PictureError, r"\(the rails\)"):
            editing._checked(picture, gap, move, "m2", "m3")


class EditedTest(unittest.TestCase):
    def test_the_move_says_where_each_cell_went(self) -> None:
        edit = edited("insert_columns", PICTURE, "A", 2)
        self.assertEqual(edit.text, insert_columns(PICTURE, "A", 2))
        # The via at A moves; the label left of it stays.
        self.assertEqual(edit.move((0, 18)), (0, 20))
        self.assertEqual(edit.move((0, 8)), (0, 8))
        # Deleting the columns before the via moves it back.
        removed = edited("delete_columns", edit.text, 19, 2)
        self.assertEqual(removed.text, PICTURE)
        self.assertIsNone(removed.move((0, 18)))
        self.assertEqual(removed.move((0, 20)), (0, 18))
        self.assertEqual(removed.move((0, 8)), (0, 8))
        inserted = edited("insert_lines", PICTURE, 2, 2)
        self.assertEqual(inserted.move((1, 18)), (3, 18))
        deleted = edited("delete_lines", inserted.text, 2, 2)
        self.assertEqual(deleted.text, PICTURE)
        self.assertIsNone(deleted.move((1, 18)))
        self.assertEqual(deleted.move((3, 18)), (1, 18))

    def test_lines_are_counted_by_number(self) -> None:
        with self.assertRaisesRegex(PictureError, "by number"):
            edited("insert_lines", PICTURE, "A")

    def test_a_move_says_what_moved_and_what_it_passed(self) -> None:
        edit = edited("move_column", OUTPUTS, "C", to=10)
        self.assertEqual(edit.text, move_column(OUTPUTS, "C", 10))
        # C's via goes to column 10; had it stayed, it would be where it was.
        self.assertEqual(edit.move((0, 12)), (0, 9))
        self.assertEqual(edit.shifted((0, 12)), (0, 12))
        # The port beside C goes along; the columns it passed shift.
        self.assertEqual(edit.move((4, 13)), (4, 10))
        self.assertEqual(edit.move((0, 10)), (0, 11))
        # Passed: the columns between, and the one the port leaves.
        self.assertEqual(edit.columns, {12})
        self.assertEqual(edit.passed, {9, 10, 11, 13})
        with self.assertRaisesRegex(PictureError, "needs a second column"):
            edited("move_column", OUTPUTS, "C")


class MoveColumnTest(unittest.TestCase):
    # A via landing on a tap's rail, and a column across one.
    LANDING = """
              A
    r   [     |              ]
        [=====*===== vss ====]
    """
    ACROSS = """
              A
    x         *
              |
    r   [=====|===== vss ====]
              |
    """

    def test_a_via_or_a_column_moves_along_a_rail(self) -> None:
        landed = """
                   A
            r   [  |                 ]
                [==*======== vss ====]
            """
        across = """
                   A
            x      *
                   |
            r   [==|======== vss ====]
                   |
            """
        self.assertEqual(move_column(self.LANDING, "A", 8), kept(landed))
        self.assertEqual(move_column(self.ACROSS, "A", 8), kept(across))

    def test_a_rail_goes_on_where_a_column_goes_in_beside_its_bracket(
        self,
    ) -> None:
        # Column 29 holds nothing on the rail's line, and goes in between the
        # row's bracket and the rail taken on beyond it: the rail goes on
        # through its new place.
        free = """
                      A           B
            y                           *
            x         *           *     |
                      |           |     *
            r   [=====*= vss =]===*
            """
        moved = """
                      A            B
            y                  *
            x         *        |   *
                      |        *   |
            r   [=====*= vss =]====*
            """
        self.assertEqual(move_column(free, 29, 20), kept(moved))

    def test_a_rail_goes_on_where_a_column_goes_in_beside_one_across_it(
        self,
    ) -> None:
        # Column 28 holds nothing on the rail's line, and goes in beside B,
        # which crosses the rail: the rail goes on through its new place.
        short = """
                      A   B
            y             |            *
            x         *   |            |
                      |   |            *
            r   [=====*===|=== vss ==]
                          |
            """
        moved = """
                      A   B
            y             |*
            x         *   ||
                      |   |*
            r   [=====*===|==== vss ==]
                          |
            """
        self.assertEqual(move_column(short, 28, 16), kept(moved))
        # So it does between two columns across it.
        twins = """
                      A   B
            y             ||           *
            x         *   ||           |
                      |   ||           *
            r   [=====*===||== vss ==]
                          ||
            """
        between = """
                      A   B
            y             |*|
            x         *   |||
                      |   |*|
            r   [=====*===|=|== vss ==]
                          | |
            """
        self.assertEqual(move_column(twins, 28, 16), kept(between))

    def test_a_column_beside_a_rails_end_moves_off_it(self) -> None:
        # It isn't on the rail, which ends at B's via.
        moved = """
                          A   B
            x             *   * |
                          |   | |
            r   [== vss ==*===* |   ]
                              | |
            """
        self.assertEqual(move_column(ENDED, 20, 22), kept(moved))
        # Nor does the rail go on to where a column goes in beside it.
        close = """
                          A   B
            y                  |     *
            x             *   *|     |
                          |   ||     *
            r   [== vss ==*===*|    ]
                              ||
            """
        beside = """
                          A   B
            y                  |*
            x             *   *||
                          |   ||*
            r   [== vss ==*===*|     ]
                              ||
            """
        self.assertEqual(move_column(close, 26, 21), kept(beside))

    def test_a_column_moves_past_another_across_a_rail(self) -> None:
        # Each stands on the rail, which goes on past the other: the
        # unnamed column moves along the rail, past B or not.
        along = """
                      A    B
            x         * |  |
                      | |  |
            r   [=====*=|==|== vss ==]
                        |  |
            """
        self.assertEqual(move_column(TWIN, 16, 13), kept(along))
        moved = """
                      A    B
            x         *   ||
                      |   ||
            r   [=====*===||== vss ==]
                          ||
            """
        self.assertEqual(move_column(TWIN, 16, "B"), kept(moved))

    def test_runs_that_end_at_the_column_follow_it(self) -> None:
        # The feed that ends at C shortens, the one that crosses it keeps
        # crossing it, and the port beside it goes along.
        moved = """
                     C     D
            c   @c --*     |
                     |     |
            d   @d --+-----*
                     |     |
                     |@    |@
            """
        self.assertEqual(move_column(OUTPUTS, "C", 10), kept(moved))

    def test_a_move_works_on_the_kept_form(self) -> None:
        # Written with its arrow apart, the label is kept a column to the
        # right, against its arrow: the move takes it from there.
        spaced = """
                         A
            r   [ x.sd ^ *   ]
                         |
            """
        moved = """
                           A
            r   [    x.sd^ * ]
                           |
            """
        self.assertEqual(move_column(spaced, "A", 17), kept(moved))

    def test_a_label_at_the_end_of_its_run_goes_along(self) -> None:
        stub = """
                        A
            r   [     x.g     ]
                        1
            a   @a -----*
            """
        moved = """
                          A
            r   [       x.g   ]
                          1
            a   @a -------*
            """
        self.assertEqual(move_column(stub, "A", 16), kept(moved))

    def test_a_column_past_the_end_holds_nothing(self) -> None:
        # Moved in, it is a column inserted there: across runs, which grow;
        # before a label rather than in its word, or between it and what it
        # touches; and before a rail's name, where the rail grows.
        for picture, before in (
            (OUTPUTS, 10),
            (OUTPUTS, 6),
            (OUTPUTS, 8),
            (RAILED, "B"),
            (RAILED, 20),
        ):
            with self.subTest(before=before):
                self.assertEqual(
                    move_column(picture, 40, before), insert_columns(picture, before)
                )
        # Nor does a move from past the end to past the end change anything.
        self.assertEqual(move_column(OUTPUTS, 40, 45), kept(OUTPUTS))

    def test_it_stays_out_of_the_margin(self) -> None:
        for column, before, message in (
            (2, 10, "column 2 is in the margin"),
            ("C", 2, "column 2 is in the margin"),
            ("C", 13, "already stands before column 13"),
            ("C", 14, "already stands before column 14"),
            ("E", 10, "no column 'E' in the header"),
        ):
            with (
                self.subTest(column=column, before=before),
                self.assertRaisesRegex(PictureError, message),
            ):
                move_column(OUTPUTS, column, before)


class SwapColumnsTest(unittest.TestCase):
    def test_each_feed_still_reaches_its_own_column(self) -> None:
        # The bank's task: outd's feed now ends before outc's column, and
        # outc's crosses outd's to reach its own. The ports go along.
        swapped = """
                        D  C
            c   @c -----+--*
                        |  |
            d   @d -----*  |
                        |  |
                        |@ |@
            """
        self.assertEqual(swap_columns(OUTPUTS, "C", "D"), kept(swapped))
        self.assertEqual(swap_columns(kept(swapped), "C", "D"), kept(OUTPUTS))

    def test_what_stays_where_a_column_was_is_passed(self) -> None:
        # The label above stays where the via in column 10 was: their
        # columns no longer overlap, which the swap passed.
        under = """
            r   [    x.g    ]
            y        *--@p
            z       *---@q
            """
        swapped = """
            r   [    x.g    ]
            y       *---@p
            z        *--@q
            """
        self.assertEqual(swap_columns(under, 9, 10), kept(swapped))

    def test_a_column_isnt_swapped_with_itself(self) -> None:
        with self.assertRaisesRegex(PictureError, "can't be swapped with itself"):
            swap_columns(OUTPUTS, "C", 13)


class MoveRefusalTest(unittest.TestCase):
    """Each move that would change more than where the column stands
    against what it passes is refused, saying why. Positions in the
    messages are the picture's before the move."""

    def refuses(self, message: str, edit: str, *args: int | str) -> None:
        text = textwrap.dedent(args[0]) if isinstance(args[0], str) else ""
        with self.assertRaisesRegex(PictureError, message):
            if edit == "move":
                move_column(text, args[1], args[2])
            else:
                swap_columns(text, args[1], args[2])

    def test_passing_a_via_on_a_run_it_crosses(self) -> None:
        self.refuses(
            r"^line 3, column 13: the column crosses the m2 run on line 3, "
            r"columns 8 to 15, and moved it would pass the via at column 16 on it",
            "move",
            OUTPUTS,
            "C",
            18,
        )

    def test_crossing_a_run_it_doesnt_cross(self) -> None:
        self.refuses(
            r"^line 1, column 16: moved, the column would cross the m2 run on "
            r"line 1, columns 8 to 12, which it doesn't now",
            "move",
            OUTPUTS,
            "D",
            "C",
        )

    # A via of column 10 on line 1, and another column's feed.
    LANDING = """
             A
    a   @a --*   @b -----*
             |           |
    """

    def test_a_via_splitting_a_run(self) -> None:
        self.refuses(
            r"^line 1, column 10: moved, the via would land on the m2 run on "
            r"line 1, columns 17 to 21, splitting it",
            "move",
            self.LANDING,
            "A",
            20,
        )

    def test_a_run_reaching_a_via(self) -> None:
        reaching = """
                     A
            a   @a --*   *-@b
                     |   |
            """
        self.refuses(
            r"^line 1, column 10: moved, the m2 run to the via would reach the "
            r"via at column 14",
            "move",
            reaching,
            "A",
            18,
        )

    def test_a_via_passing_the_other_end_of_its_run(self) -> None:
        run = """
                      A
            a   *-----*
                |     |
            """
        self.refuses(
            r"^line 1, column 11: moved, the via would pass the via at column 5, "
            "the other end of its run",
            "move",
            run,
            "A",
            4,
        )
        # In a swap, A's feed would reach the via of the column it swaps with.
        self.refuses(
            r"^line 1, column 10: moved, the m2 run to the via would reach the via "
            "of column 22",
            "swap",
            self.LANDING,
            "A",
            22,
        )

    def test_a_label_that_touches_something_else(self) -> None:
        between = """
                   A
            r   [  * x.sd ^ ---*  ]
                   |
            """
        self.refuses(
            r"^line 1, column 10: x.sd touches column 8 and something that "
            "stays, so it can't go along",
            "move",
            between,
            "A",
            6,
        )

    def test_entering_a_row(self) -> None:
        outside = """
                            A
            r   [  x.sd ^ ] |
                            |
            a   @a ---------*
            """
        self.refuses(
            r"^line 1, column 17: the column would enter row r through its bracket",
            "move",
            outside,
            "A",
            14,
        )

    def test_a_label_passing_another_of_its_bundle(self) -> None:
        # The stub's label would pass the other x.g, which would then take
        # the gate's first contact.
        bundle = """
                     A
            r   [  x.g      x.g     ]
                     1
            a   @a --*
            """
        self.refuses(
            r"\(the order of a bundle's labels, which hands out its contacts\)",
            "move",
            bundle,
            "A",
            23,
        )
        # Next to the other, it would read as one word with it.
        self.refuses(
            r"^line 1, column 8: x.g goes along with column 10, and would meet "
            "x.g at column 17",
            "move",
            bundle,
            "A",
            22,
        )

    def test_a_label_in_the_column_where_it_holds_nothing(self) -> None:
        apart = """
                     A
            r   [  x.sd ^  ]

            a   @a --*
                     |
            """
        self.refuses(
            r"^line 1, column 10: x.sd at column 8 stands in the column, which "
            "holds nothing of its own on that line",
            "move",
            apart,
            "A",
            15,
        )

    def test_a_crossing_against_a_bracket(self) -> None:
        # Next to the bracket, the crossing is drawn as the column, as the
        # kept form draws it, and a run hidden under a column doesn't read
        # as going on into a row.
        bracket = """
                    F
            a   @o -+---[---*  ]
                    |
            """
        self.refuses(
            r"^line 1, column 9: moved, the column would cross the m2 run on "
            r"line 1, columns 8 to 16, right beside row a's bracket, where the "
            "run, hidden under the column, would read as ending",
            "move",
            bracket,
            "F",
            13,
        )

    # The current mirror's rows, with iout's two drains labelled one by one:
    # the labels start in one column, so the earlier line's takes the first
    # contact.
    TIE = """
    mirror [ vss.sd↓ @vss              iin.sd+g @iin             ]
                      iout.sd↓ •
                    • iout.sd↓
    ground [───────────────────────── vss ─────────────────────────]
    """

    def test_breaking_a_tie_between_a_bundles_labels(self) -> None:
        # Moved right with its via, line 2's label would come after line 3's
        # and take the second contact. Columns inserted at its via are
        # refused too.
        bundle = r"\(the order of a bundle's labels, which hands out its contacts\)"
        self.refuses(bundle, "move", self.TIE, 28, 32)
        with self.assertRaisesRegex(PictureError, "would change what"):
            insert_columns(self.TIE, 28, 3)

    def test_the_column_going_in_inside_a_word(self) -> None:
        inside = """
                            A
            r   [  x.sd ^      ]
            x               *
                            |
            """
        self.refuses(
            r"^line 1, column 10: the column would go in between the letters of "
            "x.sd",
            "move",
            inside,
            "A",
            10,
        )

    def test_the_column_coming_out_between_two_words(self) -> None:
        between = """
                 A
            x  @p @q
            y    *
                 |
            """
        self.refuses(
            r"^line 1, column 6: taking the column out would join @p and @q",
            "move",
            between,
            "A",
            9,
        )

    def test_header_names_meeting(self) -> None:
        two = """
                    A  B
            x       *  *
                    |  |
            """
        self.refuses(
            r"^the header's names A and B would stand together, as AB",
            "move",
            two,
            "A",
            "B",
        )

    def test_a_column_beside_another_columns_port(self) -> None:
        # The port would stand between C and D, which can't be read.
        self.refuses(
            r"^line 5, column 16: moved, the column would stand next to @ at column "
            "14, which would then stand between two columns",
            "move",
            OUTPUTS,
            "D",
            15,
        )

    def test_leaving_a_rail_it_crosses(self) -> None:
        self.refuses(
            r"^line 3, column 11: the column crosses a rail here, and moved it "
            "would leave it",
            "move",
            MoveColumnTest.ACROSS,
            "A",
            21,
        )


class FacingTest(unittest.TestCase):
    def test_a_move_may_change_what_faces_what_only_with_what_it_passed(self) -> None:
        # The rule behind moves' orders across lines: the via in column 5,
        # moved over the one in column 9 on the next line, comes to face
        # it. That is a move's to make only where it passed that via; no
        # move of the tools' reaches it otherwise, as they count every
        # column whose order against what moved changes as passed.
        two = parse("a   *\nb       *\n")

        def moved(cell: tuple[int, int]) -> tuple[int, int]:
            return (0, 8) if cell == (0, 4) else cell

        def role(passed: bool) -> editing._Role:
            def judge(
                element: editing._Element, low: int, high: int
            ) -> tuple[frozenset[int], frozenset[int]]:
                went = frozenset({4}) if element == ("node", (0, 4)) else frozenset()
                by = (
                    frozenset({4})
                    if passed and element == ("node", (1, 8))
                    else frozenset()
                )
                return went, by

            return judge

        self.assertEqual(
            editing._order_kept(two, moved, role(False)),
            "which elements face each other from one line to another",
        )
        self.assertIsNone(editing._order_kept(two, moved, role(True)))


class CrossingsTest(unittest.TestCase):
    def test_what_a_moved_column_crosses_is_part_of_what_it_says(self) -> None:
        # The check behind the refusal above: with the column's crossings
        # compared, a column that crosses another run says something else,
        # even where every run joins what it joined.
        crossing = parse("a   @a -+-*  @b ---*\n        |\n")
        beside = parse("a   @a --*  @b -+--*\n                |\n")

        def moved(cell: tuple[int, int]) -> tuple[int, int]:
            # Column 8 moved to stand before column 17, from 0.
            if cell[1] == 8:
                return (cell[0], 16)
            return (cell[0], cell[1] - 1 if 8 < cell[1] < 17 else cell[1])

        self.assertEqual(
            editing._meaning(crossing, moved)[:-1],
            editing._meaning(beside, lambda cell: cell)[:-1],
        )
        self.assertNotEqual(
            editing._meaning(crossing, moved, frozenset({8}))[-1],
            editing._meaning(beside, lambda cell: cell, frozenset({16}))[-1],
        )


if __name__ == "__main__":
    unittest.main()
