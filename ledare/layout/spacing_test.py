# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of the clearance between shapes (spacing.py)."""

import unittest

from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.spacing import Obstacle


class ClearsTest(unittest.TestCase):
    def test_a_space_is_kept_by_the_squares_exactly(self) -> None:
        """At 67 mm the distance's float rounds to a space that the shapes
        are short of by less than a nanometre; the squares, which another
        language computes alike, tell them apart (decisions/rows.md, "The
        placement computes as another language can, ...")."""
        space = 67_117_699
        obstacle = Obstacle(Shape("m1", Rect(0, 0, 1, 1)), space, joins=False)
        short = Rect(67_117_699, 11_587, 67_117_700, 11_588)
        self.assertEqual(obstacle.shape.rect.distance(short), float(space))
        self.assertEqual(obstacle.shape.rect.squared_distance(short), space**2 - 1)
        self.assertFalse(obstacle.clears(short))
        self.assertTrue(obstacle.clears(Rect(space + 1, 0, space + 2, 1)))
        self.assertFalse(obstacle.clears(Rect(space, 0, space + 1, 1)))


if __name__ == "__main__":
    unittest.main()
