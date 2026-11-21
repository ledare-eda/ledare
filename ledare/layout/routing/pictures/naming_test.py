"""How an expansion names what a picture draws: by the picture's own names
for columns and lines, else by offsets from them or by numbers."""

import unittest

from ledare.layout.routing.pictures import parse
from ledare.layout.routing.pictures.naming import Names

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


if __name__ == "__main__":
    unittest.main()
