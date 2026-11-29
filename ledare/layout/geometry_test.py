# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests rectangles and transformations."""

from __future__ import annotations

import copy
import dataclasses
import itertools
import math
import pickle
import unittest
import weakref
from types import SimpleNamespace
from typing import Any

from ledare.layout.geometry import (
    Rect,
    Region,
    Transform,
    covered,
    joined,
    regions,
    regions_by,
    union_area,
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

    def test_the_inverse_undoes_it(self) -> None:
        for rotation, mirror in _ORIENTATIONS:
            transform = Transform(17, -30, rotation, mirror)
            inverse = transform.inverse()
            with self.subTest(rotation=rotation, mirror=mirror):
                self.assertEqual(transform.then(inverse), Transform())
                self.assertEqual(inverse.then(transform), Transform())
                for point in ((0, 0), (5, -2)):
                    self.assertEqual(inverse.point(*transform.point(*point)), point)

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
        with self.assertRaises(ValueError) as raised:
            Transform(rotation=45)
        self.assertEqual(
            str(raised.exception), "rotation must be a multiple of 90, not 45"
        )

    def test_moved_keeps_the_turn_and_the_mirror(self) -> None:
        self.assertEqual(
            Transform(1, 2, 90, True).moved(10, -20), Transform(11, -18, 90, True)
        )


# Edges about the ends of 64 bits, of a float's 53 and of the modulus of
# Python's hash of an int, 2^61 - 1, and those of small rectangles, in
# which -1 hashes as -2.
_EDGES = [
    -(2**63),
    -(2**63) + 1,
    -(2**61) - 1,
    -(2**61) + 1,
    -(2**53) - 1,
    -2,
    -1,
    0,
    1,
    2**53 + 1,
    2**61 - 2,
    2**61 - 1,
    2**61,
    2**63 - 2,
    2**63 - 1,
]


def _rects(edges: list[int]) -> list[Rect]:
    spans = list(itertools.combinations(sorted(set(edges)), 2))
    return [Rect(x0, y0, x1, y1) for (x0, x1) in spans for (y0, y1) in spans]


class _Index:
    """An int by `__index__`, not an int itself, as numpy's are."""

    def __init__(self, value: int) -> None:
        self.value = value

    def __index__(self) -> int:
        return self.value


def _old_point(transform: Transform, x: int, y: int) -> tuple[int, int]:
    """geometry.py's `Transform.point` as the dataclass computed it, in
    Python's ints."""
    if transform.mirror:
        y = -y
    for _ in range(transform.rotation // 90):
        x, y = -y, x
    return x + transform.x, y + transform.y


class ValueTest(unittest.TestCase):
    """What `Rect` and `Transform` keep of the frozen dataclasses that they
    replace: their fields, equality, order, hash, `repr`, copies and
    matching."""

    def test_a_rects_hash_is_its_edges_tuples(self) -> None:
        for rect in (*_rects(_EDGES), *_rects([-3, -1, 0, 2, 1000])):
            with self.subTest(rect=rect):
                self.assertEqual(hash(rect), hash((rect.x0, rect.y0, rect.x1, rect.y1)))

    def test_a_transforms_hash_is_its_fields_tuples(self) -> None:
        for x, y in itertools.product(_EDGES, (-1, 0, 7)):
            for rotation, mirror in _ORIENTATIONS:
                transform = Transform(x, y, rotation, mirror)
                with self.subTest(transform=transform):
                    self.assertEqual(hash(transform), hash((x, y, rotation, mirror)))

    def test_rects_compare_and_order_as_their_edges_tuples(self) -> None:
        rects = _rects([-1, 0, 2, 2**63 - 1])
        for a, b in itertools.product(rects, repeat=2):
            ta, tb = (a.x0, a.y0, a.x1, a.y1), (b.x0, b.y0, b.x1, b.y1)
            with self.subTest(a=a, b=b):
                self.assertEqual(
                    (a == b, a != b, a < b, a <= b, a > b, a >= b),
                    (ta == tb, ta != tb, ta < tb, ta <= tb, ta > tb, ta >= tb),
                )
        self.assertEqual(sorted(reversed(rects)), sorted(rects))

    def test_a_value_is_no_other_types_equal(self) -> None:
        rect: Any = Rect(0, 0, 1, 1)
        transform: Any = Transform()
        self.assertNotEqual(rect, (0, 0, 1, 1))
        self.assertNotEqual(transform, (0, 0, 0, False))
        self.assertNotEqual(rect, transform)
        with self.assertRaises(TypeError):
            _ = rect < (0, 0, 1, 1)
        with self.assertRaises(TypeError):
            _ = transform < Transform(1)

    def test_repr_and_str_are_the_dataclasses(self) -> None:
        self.assertEqual(repr(Rect(-1, 0, 2, 3)), "Rect(x0=-1, y0=0, x1=2, y1=3)")
        self.assertEqual(str(Rect(-1, 0, 2500, 3)), "(-0.001, 0)-(2.5, 0.003) um")
        self.assertEqual(
            repr(Transform(1, -2, 90, True)),
            "Transform(x=1, y=-2, rotation=90, mirror=True)",
        )
        self.assertEqual(
            repr(Transform()), "Transform(x=0, y=0, rotation=0, mirror=False)"
        )

    def test_made_by_name_and_frozen(self) -> None:
        rect = Rect(x0=0, y0=1, x1=2, y1=3)
        self.assertEqual(rect, Rect(0, 1, 2, 3))
        self.assertEqual(Transform(y=5, mirror=True), Transform(0, 5, 0, True))
        # A plain AttributeError, not the dataclass's FrozenInstanceError.
        for value, field in ((rect, "x0"), (Transform(), "x")):
            with self.assertRaises(AttributeError) as raised:
                setattr(value, field, 5)
            self.assertNotIsInstance(raised.exception, dataclasses.FrozenInstanceError)
        # The ints that it was given, as its fields.
        big = 2**40 + 1
        self.assertIs(Rect(0, 0, big, 1).x1, big)

    def test_no_subclass_weak_reference_or_dataclass_reflection(self) -> None:
        for kind in (Rect, Transform):
            with self.subTest(kind=kind.__name__):
                with self.assertRaises(TypeError):
                    type("Sub", (kind,), {})
                value: Any = kind(0, 0, 1, 1) if kind is Rect else kind()
                with self.assertRaises(TypeError):
                    weakref.ref(value)
                self.assertFalse(dataclasses.is_dataclass(value))

    def test_an_edge_is_an_int_of_64_bits(self) -> None:
        for edges in ((0, 0, 2**63, 1), (-(2**63) - 1, 0, 0, 1)):
            with self.subTest(edges=edges):
                with self.assertRaisesRegex(OverflowError, "past the 64 bits"):
                    Rect(*edges)
        # A float is refused, NaN too, where the dataclass took it.
        for side in (1.0, 0.5, math.nan, math.inf):
            with self.subTest(side=side):
                given: Any = side
                with self.assertRaises(TypeError):
                    Rect(0, 0, given, 1)
                with self.assertRaises(TypeError):
                    Transform(given)
        rotation: Any = 90.0
        with self.assertRaises(TypeError):
            Transform(rotation=rotation)
        mirror: Any = 1
        with self.assertRaises(TypeError):
            Transform(mirror=mirror)
        # A bool is taken as the int that it is, and held as one; so is
        # any int of `__index__`'s.
        self.assertIs(type(Rect(0, 0, True, 1).x1), int)
        self.assertEqual(Rect(0, 0, True, 1), Rect(0, 0, 1, 1))
        indexed: Any = _Index(7)
        self.assertIs(type(Rect(0, 0, indexed, 9).x1), int)
        self.assertEqual(Rect(0, 0, indexed, 9).x1, 7)

    def test_a_length_or_a_point_past_64_bits_is_pythons_int(self) -> None:
        # The dataclasses' answers, exact, where a Rust int would overflow.
        wide = Rect(-(2**63), 0, 2**63 - 1, 1)
        self.assertEqual((wide.width, wide.height), (2**64 - 1, 1))
        self.assertEqual(Rect(0, 0, 2**32, 2**32).area, 2**64)
        whole = Rect(-(2**63), -(2**63), 2**63 - 1, 2**63 - 1)
        self.assertEqual(whole.area, (2**64 - 1) ** 2)
        self.assertEqual(wide.cx, -1)
        self.assertEqual(Transform(2**63 - 1).point(1, 0), (2**63, 0))
        self.assertEqual(
            Transform(-(2**63), 0, 180).point(2**63 - 1, 0), (-(2**64) + 1, 0)
        )
        self.assertEqual(
            _old_point(Transform(5, -7, 270, True), -(2**63), 2**63 - 1),
            Transform(5, -7, 270, True).point(-(2**63), 2**63 - 1),
        )

    def test_a_point_takes_any_point_of_128_bits(self) -> None:
        # A point that a transformation put past 64 bits goes back, as the
        # dataclass's did; past 128 bits, refused.
        far = Transform(2**63 - 1)
        x, y = far.point(1, 0)
        self.assertEqual((x, y), (2**63, 0))
        self.assertEqual(far.inverse().point(x, y), (1, 0))
        for rotation, mirror in _ORIENTATIONS:
            transform = Transform(5, -7, rotation, mirror)
            for point in ((2**100, -(2**90)), (-(2**126), 3), (2**63, -(2**63) - 1)):
                with self.subTest(transform=transform, point=point):
                    moved = transform.point(*point)
                    self.assertEqual(moved, _old_point(transform, *point))
                    self.assertEqual(transform.inverse().point(*moved), point)
        with self.assertRaises(OverflowError):
            Transform().point(2**127, 0)
        with self.assertRaises(OverflowError):
            Transform(rotation=180).point(-(2**127), 0)

    def test_a_coordinate_past_64_bits_is_refused_as_made(self) -> None:
        # A value that would hold one, which no Rect or Transform holds:
        # an OverflowError, as making it of those ints is.
        top = 2**63 - 1
        edge = Rect(top - 1, 0, top, 1)
        for made in (
            lambda: edge.moved(1, 0),
            lambda: edge.grown(1),
            lambda: Rect.centered(top, 0, 2, 2),
            lambda: Transform(1).rect(edge),
            lambda: Transform(top).moved(1, 0),
            lambda: Transform(-(2**63)).inverse(),
            lambda: Transform(top).then(Transform(1)),
            lambda: Transform(1).then(Transform(top)),
        ):
            with self.assertRaisesRegex(OverflowError, "past the 64 bits"):
                made()

    def test_a_bounding_box_of_objects_with_sides_is_checked(self) -> None:
        # Objects with sides, which `Rect.bounding` reads as it reads
        # rectangles, may bound nothing: refused, as the dataclass was.
        inverted: Any = SimpleNamespace(x0=1, y0=0, x1=0, y1=1)
        with self.assertRaisesRegex(ValueError, "empty rectangle"):
            Rect.bounding([inverted])
        sides: Any = SimpleNamespace(x0=0, y0=0, x1=2, y1=3)
        self.assertEqual(Rect.bounding([sides]), Rect(0, 0, 2, 3))

    def test_a_pickle_is_of_one_build(self) -> None:
        # Made again of the fields by the class's own name: a pickle passes
        # between the processes of a build, as a sweep's workers.
        self.assertEqual(Rect(0, 1, 2, 3).__reduce__(), (Rect, (0, 1, 2, 3)))
        self.assertEqual(
            Transform(1, 2, 90, True).__reduce__(), (Transform, (1, 2, 90, True))
        )

    def test_a_squared_distance_past_128_bits_is_pythons_int(self) -> None:
        low = Rect(-(2**63), -(2**63), -(2**63) + 1, -(2**63) + 1)
        high = Rect(2**63 - 2, 2**63 - 2, 2**63 - 1, 2**63 - 1)
        gap = 2**64 - 3
        self.assertGreater(2 * gap * gap, 2**128)
        self.assertEqual(low.squared_distance(high), 2 * gap * gap)
        self.assertEqual(high.distance(low), math.sqrt(2 * gap * gap))
        # Within 128 bits, the Rust's own.
        near = Rect(-(2**63), 0, -(2**63) + 1, 1)
        self.assertEqual(
            near.squared_distance(Rect(2**63 - 2, 0, 2**63 - 1, 1)), gap * gap
        )

    def test_copies_and_pickles_are_new_and_equal(self) -> None:
        for value in (Rect(0, -1, 2**62, 3), Transform(4, -5, 270, True)):
            for copied in (
                copy.copy(value),
                copy.deepcopy(value),
                pickle.loads(pickle.dumps(value)),
            ):
                with self.subTest(value=value, copied=copied):
                    self.assertEqual(copied, value)
                    self.assertIsNot(copied, value)
                    self.assertIs(type(copied), type(value))

    def test_matched_by_position_and_by_name(self) -> None:
        match Rect(1, 2, 3, 4):
            case Rect(x0, y0, x1=x1, y1=y1):
                self.assertEqual((x0, y0, x1, y1), (1, 2, 3, 4))
            case _:
                self.fail("no match")
        match Transform(1, 2, 90, True):
            case Transform(x, y, rotation, mirror):
                self.assertEqual((x, y, rotation, mirror), (1, 2, 90, True))
            case _:
                self.fail("no match")

    def test_values_are_geometrys(self) -> None:
        self.assertEqual(Rect.__module__, "ledare.layout.geometry")
        self.assertEqual(Transform.__module__, "ledare.layout.geometry")
        self.assertEqual((Rect.__name__, Transform.__name__), ("Rect", "Transform"))


if __name__ == "__main__":
    unittest.main()
