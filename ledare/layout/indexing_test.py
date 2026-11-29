# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests indexing.py: the index of rectangles by the squares of a grid,
and the disjoint sets."""

from __future__ import annotations

import unittest

from ledare.layout.geometry import Rect
from ledare.layout.indexing import Index, Sets


class IndexTest(unittest.TestCase):
    def test_near_finds_the_rectangles_that_share_a_square(self) -> None:
        """What it finds near a rectangle is each that shares a square of
        the grid, 2 um a side, with it, overlapping or not, each once."""
        index = Index()
        index.add(0, Rect(0, 0, 100, 100))
        index.add(1, Rect(5000, 5000, 5100, 5100))
        # Over the corner of four squares.
        index.add(2, Rect(1900, 1900, 2100, 2100))
        self.assertEqual(index.near(Rect(0, 0, 10, 10)), {0, 2})
        self.assertEqual(index.near(Rect(2050, 2050, 2060, 2060)), {2})
        self.assertEqual(index.near(Rect(0, 0, 6000, 6000)), {0, 1, 2})
        self.assertEqual(index.near(Rect(9000, 9000, 9100, 9100)), set())

    def test_negative_coordinates(self) -> None:
        """Squares left of and below the origin hold their rectangles too."""
        index = Index()
        index.add(0, Rect(-2500, -2500, -2400, -2400))
        self.assertEqual(index.near(Rect(-2100, -2100, -2050, -2050)), {0})
        self.assertEqual(index.near(Rect(0, 0, 10, 10)), set())


class SetsTest(unittest.TestCase):
    def test_sets_join_at_their_least_member(self) -> None:
        sets = Sets()
        self.assertEqual([sets.new() for _ in range(4)], [0, 1, 2, 3])
        sets.union(3, 1)
        self.assertEqual([sets.find(i) for i in range(4)], [0, 1, 2, 1])
        sets.union(2, 3)
        sets.union(0, 2)
        self.assertEqual([sets.find(i) for i in range(4)], [0, 0, 0, 0])

    def test_a_count_to_begin_with_and_more_after(self) -> None:
        """Sets made with a count hold those integers, and grow from there."""
        sets = Sets(3)
        self.assertEqual(sets.new(), 3)
        sets.union(3, 2)
        self.assertEqual([sets.find(i) for i in range(4)], [0, 1, 2, 2])
        with self.assertRaises(IndexError):
            sets.find(4)


if __name__ == "__main__":
    unittest.main()
