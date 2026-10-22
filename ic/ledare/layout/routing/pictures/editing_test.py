"""Editing a picture's positions without changing what it says."""

import textwrap
import unittest

from ic.ledare.layout.routing.pictures import PictureError, parse
from ic.ledare.layout.routing.pictures.editing import (
    delete_columns,
    delete_lines,
    edited,
    insert_columns,
    insert_lines,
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


class InsertColumnsTest(unittest.TestCase):
    def test_runs_and_rails_across_the_boundary_grow(self) -> None:
        edited = insert_columns(PICTURE, "A", 2)
        self.assertEqual(
            edited,
            textwrap.dedent(
                """\
                                    A
                top  [ x.sd ↑ ━━━━━━•      ]  # a row
                                    ║
                      y.sd ↓ ━━━━━━━║━━━•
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
                self.assertEqual(edited[1], "top  [    x.sd ↑ ━━━━•      ]  # a row")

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
    TWO_LABELS = "r [ x.sd ↑ •      ]\n  [   • x.sd ↑    ]\n      ║\nx     •\n"

    def test_a_bundles_labels_keep_their_order(self) -> None:
        with self.assertRaisesRegex(PictureError, "would change what"):
            insert_columns(self.TWO_LABELS, 11, 6)
        edited = lines(insert_columns(self.TWO_LABELS, 5, 6))
        self.assertLess(edited[0].index("x.sd"), edited[1].index("x.sd"))


class DeleteColumnsTest(unittest.TestCase):
    def test_deleting_what_inserting_added_restores_the_picture(self) -> None:
        edited = insert_columns(PICTURE, "A", 2)
        self.assertEqual(delete_columns(edited, 19, 2), PICTURE)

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
            delete_columns(MIRROR, 12)


class EditedTest(unittest.TestCase):
    def test_the_move_says_where_each_cell_went(self) -> None:
        edit = edited("insert_columns", PICTURE, "A", 2)
        self.assertEqual(edit.text, insert_columns(PICTURE, "A", 2))
        # The via at A moves; the label left of it stays.
        self.assertEqual(edit.move((0, 18)), (0, 20))
        self.assertEqual(edit.move((0, 7)), (0, 7))
        # Deleting the columns before the via moves it back.
        removed = edited("delete_columns", edit.text, 19, 2)
        self.assertEqual(removed.text, PICTURE)
        self.assertIsNone(removed.move((0, 18)))
        self.assertEqual(removed.move((0, 20)), (0, 18))
        self.assertEqual(removed.move((0, 7)), (0, 7))
        inserted = edited("insert_lines", PICTURE, 2, 2)
        self.assertEqual(inserted.move((1, 18)), (3, 18))
        deleted = edited("delete_lines", inserted.text, 2, 2)
        self.assertEqual(deleted.text, PICTURE)
        self.assertIsNone(deleted.move((1, 18)))
        self.assertEqual(deleted.move((3, 18)), (1, 18))

    def test_lines_are_counted_by_number(self) -> None:
        with self.assertRaisesRegex(PictureError, "by number"):
            edited("insert_lines", PICTURE, "A")


if __name__ == "__main__":
    unittest.main()
