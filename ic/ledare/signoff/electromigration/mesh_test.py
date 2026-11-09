"""Tests mesh.py: the mesh of the union of a net's shapes on a layer, its
cells, faces and cross-sections, and the overlaps at a corner that narrow
it."""

from __future__ import annotations

import unittest

import numpy as np

from ic.ledare.layout.geometry import Rect
from ic.ledare.signoff.electromigration.mesh import _lines, meshed, narrow_corners


class MeshTest(unittest.TestCase):
    """The mesh of the union of a net's shapes on a layer."""

    def test_its_cells_tile_the_metal_within_their_bounds(self) -> None:
        rects = [
            Rect(0, 0, 10000, 400),
            Rect(9600, 0, 10000, 5000),
            Rect(3000, 385, 6000, 1400),
        ]
        for size, aspect in ((280, 3.0), (140, 1.5)):
            mesh = meshed(rects, size, aspect)
            area = sum((x1 - x0) * (y1 - y0) for x0, y0, x1, y1 in mesh.cells)
            self.assertAlmostEqual(area, 10000 * 400 + 400 * 4600 + 3000 * 1000)
            for x0, y0, x1, y1 in mesh.cells:
                w, h = x1 - x0, y1 - y0
                self.assertLessEqual(max(w, h), size + 1e-6)
                self.assertLessEqual(max(w, h) / min(w, h), aspect + 1e-6)
                self.assertTrue(
                    any(
                        r.x0 <= x0 and x1 <= r.x1 and r.y0 <= y0 and y1 <= r.y1
                        for r in rects
                    )
                )

    def test_the_grid_lines_split_each_interval_evenly(self) -> None:
        np.testing.assert_allclose(
            _lines([0, 1000, 1500], 400), [0, 1000 / 3, 2000 / 3, 1000, 1250, 1500]
        )
        np.testing.assert_allclose(_lines([0, 300], 400), [0, 300])

    def test_a_wires_cells_faces_and_cross_sections(self) -> None:
        """A wire 1 um long and 0.2 um wide, meshed at most 0.25 um long: four
        cells along it; a face between each two, of their shared edge, 0.2
        um, over the distance between their centres, 0.25 um; and on each
        grid line across it, a cross-section from edge to edge, of its
        face."""
        mesh = meshed([Rect(0, 0, 1000, 200)], 250, 3.0)
        self.assertEqual(mesh.cells, [(x, 0, x + 250, 200) for x in (0, 250, 500, 750)])
        self.assertEqual((mesh.a, mesh.b), ([0, 1, 2], [1, 2, 3]))
        np.testing.assert_allclose(mesh.factor, [0.8] * 3)
        self.assertEqual(
            mesh.sections,
            [("x", at, 0, 200, [k]) for k, at in enumerate((250, 500, 750))],
        )
        # Where a point is, and what a rectangle overlaps.
        self.assertEqual(mesh.at(250, 100), [0, 1])
        self.assertEqual(mesh.at(100, 100), [0])
        self.assertEqual(mesh.at(2000, 100), [])
        self.assertEqual(mesh.over(Rect(200, 50, 300, 150)), [0, 1])
        self.assertEqual(mesh.over(Rect(250, 0, 500, 200)), [1])

    def test_a_cuts_edges_are_grid_lines_within_the_metal(self) -> None:
        """The edges of a cut that joins the layer are grid lines where they
        fall within the metal's span, so that the cut covers whole cells;
        those outside it add none."""
        cuts = [Rect(-100, 50, 100, 150), Rect(1500, 0, 1700, 200)]
        mesh = meshed([Rect(0, 0, 1000, 200)], 2000, 3.0, cuts)
        self.assertEqual(mesh.xs.tolist(), [0, 100, 1000])
        self.assertEqual(mesh.ys.tolist(), [0, 50, 150, 200])

    def test_a_long_block_is_split_along_its_length(self) -> None:
        """A grid rectangle more than `aspect` times as long as it is wide
        is split along its length, into cells joined by faces of their
        own, which no cross-section takes: the wire's only grid lines are
        its ends."""
        mesh = meshed([Rect(0, 0, 1000, 200)], 2000, 3.0)
        self.assertEqual(mesh.cells, [(0, 0, 500, 200), (500, 0, 1000, 200)])
        self.assertEqual((mesh.a, mesh.b), ([0], [1]))
        np.testing.assert_allclose(mesh.factor, [200 / 500])
        self.assertEqual(mesh.sections, [])

    def test_a_cross_section_runs_from_edge_to_edge(self) -> None:
        """On a grid line, a cross-section runs across the union from edge to
        edge, over the blocks that it passes, and two pieces of metal that
        the line crosses apart are a cross-section each; an L's arms meet
        its corner across a line of each axis."""
        wide = meshed([Rect(0, 0, 1000, 800)], 500, 3.0)
        self.assertEqual(
            [section[:4] for section in wide.sections],
            [("x", 500, 0, 800), ("y", 400, 0, 1000)],
        )
        self.assertEqual([len(section[4]) for section in wide.sections], [2, 2])
        apart = meshed([Rect(0, 0, 1000, 200), Rect(0, 400, 1000, 600)], 500, 3.0)
        self.assertEqual(
            [section[:4] for section in apart.sections],
            [("x", 500, 0, 200), ("x", 500, 400, 600)],
        )
        corner = meshed([Rect(0, 0, 1000, 200), Rect(800, 0, 1000, 1000)], 5000, 3.0)
        self.assertEqual(
            [section[:4] for section in corner.sections],
            [("x", 800, 0, 200), ("y", 200, 800, 1000)],
        )

    def test_shapes_that_overlap_only_at_a_corner_narrowly(self) -> None:
        """Two 1.5 um wires that overlap 0.3 um by 0.3 um at a corner, where
        the metal narrows to the overlap's diagonal, 0.42 um; not where the
        overlap's diagonal is wider than either wire, where one overlaps the
        other across its whole width, or where they only touch; and a third
        shape over the corner doesn't change it."""
        a = Rect(0, 0, 10000, 1500)
        b = Rect(9700, 1200, 11200, 11200)
        self.assertEqual(
            list(narrow_corners([a, b])), [(a, b, Rect(9700, 1200, 10000, 1500))]
        )
        for other in (
            Rect(8800, 300, 10300, 10300),
            Rect(8500, 0, 10000, 10000),
            Rect(9700, 1200, 10000, 11200),
            Rect(10000, 1500, 11500, 11500),
        ):
            with self.subTest(other=str(other)):
                self.assertEqual(list(narrow_corners([a, other])), [])
        filled = [a, b, Rect(9500, 1000, 10200, 1700)]
        self.assertEqual(
            list(narrow_corners(filled)), [(a, b, Rect(9700, 1200, 10000, 1500))]
        )


if __name__ == "__main__":
    unittest.main()
