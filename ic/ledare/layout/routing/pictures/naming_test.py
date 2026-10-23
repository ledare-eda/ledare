"""How an expansion names what a picture draws: by the picture's own names
for columns and lines, else by offsets from them or by numbers."""

import unittest

from ic.ledare.layout.routing.pictures import PictureError, parse
from ic.ledare.layout.routing.pictures.editing import edited
from ic.ledare.layout.routing.pictures.naming import Names

# Columns A and B and lines x and y are named; a track leaves for the right
# edge from B, another comes from the left edge to A, A falls to the bottom
# edge, and column 3 and the last two lines have no names.
PICTURE = """
     A     B
x    *-----*--->
     |     |
y <--*-----*
     |
     v
"""


# Nothing is named but the last line.
BOX = """
  *---*
  |   |
x *---*
"""


class NamesTest(unittest.TestCase):
    def test_by_the_pictures_names(self) -> None:
        picture = parse(PICTURE)
        found = Names(picture)
        self.assertEqual(found.via((0, 5)), "via.A.x")
        self.assertEqual(found.via((2, 11)), "via.B.y")
        # As a bend or a run's free end there would be.
        self.assertEqual(found.bend((2, 11)), "bend.B.y")
        self.assertEqual(found.end((2, 11)), "end.B.y")
        wires = sorted(found.wire(run) for run in picture.runs)
        self.assertEqual(
            wires,
            [
                "wire.A.x-y",
                "wire.A.y-y+2",
                "wire.B.x-y",
                "wire.x.A-B",
                "wire.x.B-B+4",
                "wire.y.A-B",
                "wire.y.C3-A",
            ],
        )
        self.assertEqual(
            sorted(found.edge(cell, side) for cell, side in picture.edges.items()),
            ["edge.A.bottom", "edge.x.right", "edge.y.left"],
        )

    def test_without_a_name_before_by_its_number(self) -> None:
        # No column is named left of column 3, nor any line above BOX's x.
        found = Names(parse(PICTURE))
        self.assertEqual(found.column(2), "C3")
        self.assertEqual(found.column(6), "A+1")
        self.assertEqual(found.line(4), "y+2")
        box = parse(BOX)
        self.assertEqual(
            sorted(Names(box).via(cell) for cell in box.nodes),
            ["via.C3.L1", "via.C3.x", "via.C7.L1", "via.C7.x"],
        )

    def test_names_survive_the_edits_that_keep_their_names_order(self) -> None:
        # Every edit that the tools accept keeps the name of an element
        # whose column and line have names, and of one that counts from
        # them unless the edit comes between; numbers change with an edit
        # before them.
        before = parse(PICTURE)
        old = Names(before)
        width = max(len(line) for line in before.lines)
        tried = 0
        for operation, count in (
            ("insert_columns", width + 1),
            ("delete_columns", width),
            ("insert_lines", len(before.lines)),
            ("delete_lines", len(before.lines)),
        ):
            for at in range(1, count + 1):
                try:
                    edit = edited(operation, PICTURE, at)
                except PictureError:
                    continue
                tried += 1
                after = parse(edit.text)
                new = Names(after)
                for cell in before.nodes:
                    moved = edit.move(cell)
                    assert moved is not None
                    with self.subTest(operation=operation, at=at, cell=cell):
                        self.assertEqual(new.via(moved), old.via(cell))
                # A line inserted between y and the arrow's line moves the
                # arrow's line from y+2.
                if (operation, at) == ("insert_lines", 4):
                    self.assertEqual(new.line(5), "y+3")
        self.assertGreater(tried, 10)

    def test_a_move_takes_a_columns_name_along(self) -> None:
        before = parse(PICTURE)
        edit = edited("move_column", PICTURE, "B", to=15)
        after = parse(edit.text)
        self.assertLess(before.column("B"), after.column("B"))
        for cell in before.nodes:
            moved = edit.move(cell)
            assert moved is not None
            self.assertEqual(Names(after).via(moved), Names(before).via(cell))


if __name__ == "__main__":
    unittest.main()
