"""Tests rectangles and transformations."""

from __future__ import annotations

import itertools
import unittest

from ic.ledare.layout.geometry import (
    Rect,
    Region,
    Transform,
    covered,
    joined,
    regions,
    regions_by,
    union_area,
    within,
)

_ORIENTATIONS = [
    (rotation, mirror) for mirror in (False, True) for rotation in (0, 90, 180, 270)
]


def _expected(transform: Transform, x: int, y: int) -> tuple[int, int]:
    """Where `transform` takes (x, y), worked out with complex numbers:
    mirroring about the x axis is conjugation, and rotating by 90 degrees
    multiplies by i."""
    z = complex(x, y)
    if transform.mirror:
        z = z.conjugate()
    z *= 1j ** (transform.rotation // 90)
    return round(z.real) + transform.x, round(z.imag) + transform.y


class RectTest(unittest.TestCase):
    def test_must_not_be_empty(self) -> None:
        for coordinates in ((0, 0, 0, 5), (0, 0, 5, 0), (5, 0, 0, 5), (0, 5, 5, 0)):
            with self.subTest(coordinates=coordinates):
                with self.assertRaisesRegex(ValueError, "empty rectangle"):
                    Rect(*coordinates)

    def test_size_and_centre(self) -> None:
        rect = Rect(-30, 10, 70, 41)
        self.assertEqual((rect.width, rect.height, rect.area), (100, 31, 3100))
        self.assertEqual((rect.cx, rect.cy), (20, 25))
        # Rounded down, also below zero.
        self.assertEqual(Rect(-3, -3, 0, 0).cx, -2)

    def test_centered_puts_the_odd_nanometer_on_the_high_side(self) -> None:
        self.assertEqual(Rect.centered(0, 0, 4, 6), Rect(-2, -3, 2, 3))
        self.assertEqual(Rect.centered(0, 0, 3, 5), Rect(-1, -2, 2, 3))
        self.assertEqual(Rect.centered(-10, 7, 3, 1), Rect(-11, 7, -8, 8))

    def test_bounding(self) -> None:
        rects = [Rect(0, 0, 10, 10), Rect(-5, 20, 0, 30), Rect(3, -7, 4, 1)]
        self.assertEqual(Rect.bounding(rects), Rect(-5, -7, 10, 30))
        self.assertEqual(Rect.bounding(iter(rects)), Rect(-5, -7, 10, 30))
        with self.assertRaisesRegex(ValueError, "no rectangles"):
            Rect.bounding([])

    def test_moved_and_grown(self) -> None:
        rect = Rect(0, 0, 100, 50)
        self.assertEqual(rect.moved(-10, 5), Rect(-10, 5, 90, 55))
        self.assertEqual(rect.grown(10), Rect(-10, -10, 110, 60))
        self.assertEqual(rect.grown(10, 0), Rect(-10, 0, 110, 50))
        self.assertEqual(rect.grown(-20, -5), Rect(20, 5, 80, 45))
        with self.assertRaisesRegex(ValueError, "empty rectangle"):
            rect.grown(0, -25)

    def test_union(self) -> None:
        self.assertEqual(
            Rect(0, 0, 10, 10).union(Rect(20, -5, 30, 5)), Rect(0, -5, 30, 10)
        )

    def test_union_area_counts_each_point_once(self) -> None:
        a, b = Rect(0, 0, 10, 10), Rect(5, 5, 15, 15)
        self.assertEqual(union_area([]), 0)
        self.assertEqual(union_area([a]), 100)
        self.assertEqual(union_area([a, a]), 100)
        self.assertEqual(union_area([a, b]), 175)
        self.assertEqual(union_area([a, Rect(2, 2, 3, 3)]), 100)
        self.assertEqual(union_area([a, Rect(10, 0, 20, 10)]), 200)
        # A cross: two bars over each other, and a third under both.
        bars = [Rect(0, 4, 10, 6), Rect(4, 0, 6, 10), Rect(3, 3, 7, 7)]
        self.assertEqual(union_area(bars), 20 + 20 - 4 + 16 - 12)

    def test_overlaps_and_touches(self) -> None:
        a = Rect(0, 0, 10, 10)
        cases = {
            "overlapping": (Rect(5, 5, 15, 15), True, True),
            "inside": (Rect(2, 2, 3, 3), True, True),
            "sharing an edge": (Rect(10, 2, 20, 8), False, True),
            "sharing part of an edge": (Rect(-5, 10, 1, 20), False, True),
            "sharing a corner": (Rect(10, 10, 20, 20), False, False),
            "apart": (Rect(11, 0, 20, 10), False, False),
        }
        for name, (b, overlaps, touches) in cases.items():
            with self.subTest(name):
                self.assertEqual(a.overlaps(b), overlaps)
                self.assertEqual(b.overlaps(a), overlaps)
                self.assertEqual(a.touches(b), touches)
                self.assertEqual(b.touches(a), touches)

    def test_contains(self) -> None:
        a = Rect(0, 0, 10, 10)
        self.assertTrue(a.contains(a))
        self.assertTrue(a.contains(Rect(0, 3, 10, 4)))
        self.assertFalse(a.contains(Rect(0, 3, 11, 4)))
        self.assertFalse(Rect(0, 3, 10, 4).contains(a))

    def test_distance(self) -> None:
        a = Rect(0, 0, 10, 10)
        self.assertEqual(a.distance(Rect(15, 0, 20, 10)), 5.0)
        self.assertEqual(a.distance(Rect(0, -20, 10, -7)), 7.0)
        # Diagonally apart: from corner to corner.
        self.assertEqual(a.distance(Rect(13, 14, 20, 20)), 5.0)
        self.assertEqual(Rect(13, 14, 20, 20).distance(a), 5.0)
        self.assertEqual(a.distance(Rect(10, 10, 20, 20)), 0.0)
        self.assertEqual(a.distance(Rect(5, 5, 20, 20)), 0.0)

    def test_squared_distance_is_exact(self) -> None:
        a = Rect(0, 0, 10, 10)
        self.assertEqual(a.squared_distance(Rect(13, 14, 20, 20)), 25)
        self.assertEqual(a.squared_distance(Rect(5, 5, 20, 20)), 0)
        # 1 nm short of a space of 100 mm diagonally: the squares tell it
        # apart, as a comparison of the distances must.
        far = Rect(10 + 60_000_000, 10 + 80_000_000, 10 + 60_000_001, 10 + 80_000_001)
        self.assertEqual(a.squared_distance(far), 100_000_000**2)
        nearer = Rect(
            10 + 60_000_000, 10 + 79_999_999, 10 + 60_000_001, 10 + 80_000_000
        )
        self.assertLess(a.squared_distance(nearer), 100_000_000**2)
        self.assertEqual(a.distance(far), 100_000_000.0)

    def test_proto_round_trip(self) -> None:
        rect = Rect(-1_000_000_000_000, -7, 3, 1_000_000_000_000)
        proto = rect.proto()
        self.assertEqual(
            (proto.x0, proto.y0, proto.x1, proto.y1), (-(10**12), -7, 3, 10**12)
        )
        self.assertEqual(Rect.of(proto), rect)

    def test_str_is_in_micrometers(self) -> None:
        self.assertEqual(str(Rect(-150, 0, 1000, 2345)), "(-0.15, 0)-(1, 2.345) um")


class ConductorTest(unittest.TestCase):
    def test_covered_by_fractured_or_coalesced_rects(self) -> None:
        rect = Rect(0, 0, 100, 100)
        self.assertTrue(covered(rect, [Rect(-10, -10, 110, 110)]))
        self.assertTrue(covered(rect, [Rect(0, 0, 60, 100), Rect(50, 0, 100, 100)]))
        self.assertFalse(covered(rect, [Rect(0, 0, 60, 100), Rect(70, 0, 100, 100)]))
        self.assertFalse(covered(rect, []))

    def test_within_a_region(self) -> None:
        """A rectangle lies in a region that covers it, however fractured;
        out of one that it only touches; across one that covers a part."""
        rect = Rect(0, 0, 100, 100)
        self.assertEqual(within(rect, [Rect(-10, -10, 110, 110)]), "in")
        self.assertEqual(
            within(rect, [Rect(-10, -10, 50, 110), Rect(50, -10, 110, 110)]), "in"
        )
        self.assertEqual(within(rect, [Rect(100, 0, 200, 100)]), "out")
        self.assertEqual(within(rect, []), "out")
        self.assertEqual(within(rect, [Rect(50, -10, 110, 110)]), "across")
        self.assertEqual(
            within(rect, [Rect(-10, -10, 40, 110), Rect(60, -10, 110, 110)]), "across"
        )

    def test_regions_join_what_touches(self) -> None:
        """Rectangles that overlap or share a stretch of edge join, through
        others too; a corner alone or a gap doesn't."""
        rects = [
            Rect(0, 0, 10, 10),
            Rect(20, 0, 30, 10),
            Rect(10, 0, 20, 5),
            Rect(30, 10, 40, 20),
            Rect(50, 0, 60, 10),
        ]
        self.assertEqual(regions(rects), [[0, 1, 2], [3], [4]])

    def test_regions_by_key_join_only_their_own(self) -> None:
        """Touching rectangles of one key join; of another key, or of none,
        they don't; each is labelled by its region's first index."""
        rects = [
            Rect(0, 0, 10, 10),
            Rect(10, 0, 20, 10),
            Rect(20, 0, 30, 10),
            Rect(30, 0, 40, 10),
            Rect(5, 5, 15, 15),
        ]
        keys = ["a", "b", "a", None, "a"]
        self.assertEqual(regions_by(rects, keys), [0, 1, 2, 3, 0])

    def test_the_part_of_a_region_that_holds_a_rectangle(self) -> None:
        wells = Region(
            [Rect(0, 0, 50, 100), Rect(50, 0, 100, 100), Rect(200, 0, 300, 100)]
        )
        self.assertEqual(wells.lying(Rect(40, 10, 60, 20)), ("in", 0))
        self.assertEqual(wells.lying(Rect(60, 10, 70, 20)), ("in", 0))
        self.assertEqual(wells.lying(Rect(210, 10, 220, 20)), ("in", 2))
        self.assertEqual(wells.lying(Rect(90, 10, 210, 20)), ("across", None))
        self.assertEqual(wells.lying(Rect(120, 10, 130, 20)), ("out", None))

    def test_filled_facing_gap_is_a_join_but_unfilled_notch_is_not(self) -> None:
        arm = Rect(0, 0, 1000, 200)
        strap = Rect(1100, 100, 1300, 2000)
        rail = Rect(0, 0, 1500, 200)
        self.assertTrue(joined(arm, strap, [arm, strap, rail]))
        self.assertTrue(joined(strap, arm, [arm, strap, rail]))
        self.assertFalse(joined(arm, strap, [arm, strap]))
        # The same relation rotated through 90 degrees.
        vertical = Rect(0, 0, 200, 1000)
        horizontal = Rect(100, 1100, 2000, 1300)
        bridge = Rect(0, 0, 200, 1500)
        self.assertTrue(joined(vertical, horizontal, [vertical, horizontal, bridge]))
        self.assertFalse(joined(vertical, horizontal, [vertical, horizontal]))


class TransformTest(unittest.TestCase):
    def test_points_in_every_orientation(self) -> None:
        for rotation, mirror in _ORIENTATIONS:
            transform = Transform(100, -200, rotation, mirror)
            for point in ((0, 0), (3, 1), (-7, 5)):
                with self.subTest(rotation=rotation, mirror=mirror, point=point):
                    self.assertEqual(
                        transform.point(*point), _expected(transform, *point)
                    )

    def test_some_orientations_by_hand(self) -> None:
        # Mirroring comes first, then rotating, then moving.
        self.assertEqual(Transform(rotation=90).point(1, 2), (-2, 1))
        self.assertEqual(Transform(mirror=True).point(1, 2), (1, -2))
        self.assertEqual(Transform(rotation=90, mirror=True).point(1, 2), (2, 1))
        self.assertEqual(Transform(10, 20, 270).point(1, 2), (12, 19))

    def test_rects_in_every_orientation(self) -> None:
        rect = Rect(10, 20, 40, 30)
        corners = [(x, y) for x in (rect.x0, rect.x1) for y in (rect.y0, rect.y1)]
        for rotation, mirror in _ORIENTATIONS:
            transform = Transform(-5, 7, rotation, mirror)
            with self.subTest(rotation=rotation, mirror=mirror):
                moved = [_expected(transform, x, y) for x, y in corners]
                self.assertEqual(
                    transform.rect(rect),
                    Rect(
                        min(x for x, _ in moved),
                        min(y for _, y in moved),
                        max(x for x, _ in moved),
                        max(y for _, y in moved),
                    ),
                )

    def test_then_is_applying_both(self) -> None:
        for (r1, m1), (r2, m2) in itertools.product(_ORIENTATIONS, repeat=2):
            inner = Transform(3, -11, r1, m1)
            outer = Transform(-20, 50, r2, m2)
            both = inner.then(outer)
            with self.subTest(inner=inner, outer=outer):
                for point in ((0, 0), (1, 0), (0, 1), (13, -4)):
                    self.assertEqual(
                        both.point(*point), outer.point(*inner.point(*point))
                    )

    def test_identity(self) -> None:
        self.assertEqual(Transform().point(3, -4), (3, -4))
        self.assertEqual(
            Transform().then(Transform(1, 2, 90, True)), Transform(1, 2, 90, True)
        )

    def test_rotation_must_be_a_right_angle(self) -> None:
        for rotation in (45, -90, 360):
            with self.subTest(rotation=rotation):
                with self.assertRaisesRegex(ValueError, "multiple of 90, not"):
                    Transform(rotation=rotation)


if __name__ == "__main__":
    unittest.main()
