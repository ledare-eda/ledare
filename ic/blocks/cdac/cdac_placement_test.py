"""Tests for the capacitor array's common-centroid placement."""

from __future__ import annotations

import unittest
from collections import Counter

from ic.blocks.cdac.cdac_placement import common_centroid, shape


class CommonCentroidTest(unittest.TestCase):
    def test_every_unit_once(self) -> None:
        for bits in range(1, 8):
            with self.subTest(bits=bits):
                grid = common_centroid(bits)
                counts = Counter(name for row in grid for name in row if name)
                expected = {f"C{k}": 2**k for k in range(bits)} | {"CD": 1}
                self.assertEqual(dict(counts), expected)
                rows, columns = shape(2**bits)
                self.assertEqual((len(grid), len(grid[0])), (rows, columns))
                self.assertEqual((rows % 2, columns % 2), (1, 1))

    def test_centroids_at_the_centre(self) -> None:
        for bits in range(1, 8):
            with self.subTest(bits=bits):
                grid = common_centroid(bits)
                centre = (len(grid) // 2, len(grid[0]) // 2)
                self.assertEqual(grid[centre[0]][centre[1]], "C0")
                for k in range(bits):
                    cells = [
                        (r, c)
                        for r, row in enumerate(grid)
                        for c, name in enumerate(row)
                        if name == f"C{k}"
                    ]
                    total = [sum(cell[i] - centre[i] for cell in cells) for i in (0, 1)]
                    self.assertEqual(total, [0, 0], f"C{k}")

    def test_dummy_and_empty_cells_in_the_corners(self) -> None:
        grid = common_centroid(5)
        self.assertEqual(shape(32), (5, 7))
        corners = sorted(grid[r][c] for r in (0, 4) for c in (0, 6))
        self.assertEqual(corners, ["", "", "", "CD"])

    def test_units_spread_to_the_edges_in_proportion(self) -> None:
        """Half of each capacitor's units of two or more are at the edges,
        as half of the array's are."""
        grid = common_centroid(5)
        edge = Counter(
            name
            for r, row in enumerate(grid)
            for c, name in enumerate(row)
            if name and min(r, len(grid) - 1 - r, c, len(row) - 1 - c) == 0
        )
        for k in range(2, 5):
            self.assertEqual(edge[f"C{k}"], 2**k // 2, f"C{k}")

    def test_at_least_one_bit(self) -> None:
        with self.assertRaisesRegex(ValueError, "at least one bit"):
            common_centroid(0)


if __name__ == "__main__":
    unittest.main()
