"""Tests the lowering's distances in whole nm, by integers
(proposals/lowering_in_rust.md, "Exactness"): `rounded_root` is Python's
`round` of the float root, for every square below 10^6 and for seeded ones
whose roots reach 2^24 nm; and a distance's square compared with a length's
square answers as the float distance compared with the length did, as the
arrays' rule compares them (array_rule.py), at the spaces about every
distance of two unit squares less than 300 nm apart along each axis and on
seeded pairs of rectangles; and at their bound, 2^25 nm, below which each
equals the float form that it replaces, and past which each is exact where
the float differs."""

from __future__ import annotations

import math
import random
import unittest

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.lowering.placing import Expr, Footprint, at, rounded_root


class RoundedRootTest(unittest.TestCase):
    def test_every_small_square(self) -> None:
        for square in range(10**6):
            self.assertEqual(rounded_root(square), round(square**0.5), square)

    def test_seeded_squares_up_to_roots_of_2_to_the_24(self) -> None:
        rng = random.Random(24)
        for _ in range(200_000):
            square = rng.randrange((2**24) ** 2)
            self.assertEqual(rounded_root(square), round(square**0.5), square)
        # Each side of every half between whole roots, near the top.
        for root in range(2**24 - 1000, 2**24):
            below = root * root + root  # (root + 1/2)^2 - 1/4
            self.assertEqual(rounded_root(below), root)
            self.assertEqual(rounded_root(below + 1), root + 1)


class BoundTest(unittest.TestCase):
    def test_a_root_rounds_as_the_float_below_2_to_the_25(self) -> None:
        # Each side of every half between whole roots just below 2^25 nm.
        for root in range(2**25 - 2000, 2**25):
            for square in (root * root + root, root * root + root + 1):
                self.assertEqual(rounded_root(square), round(square**0.5), square)

    def test_past_it_the_root_is_exact_where_the_float_differs(self) -> None:
        # A square whose root, 33558849.49999998, the float rounds up.
        square = 1126196379763650
        root = math.isqrt(square)
        self.assertLessEqual(square - root * root, root)
        self.assertEqual(rounded_root(square), root)
        self.assertEqual(round(square**0.5), root + 1)

    def test_a_square_compares_as_the_float_below_2_to_the_25(self) -> None:
        # Spaces just below 2^25 nm, each with distances whose squares
        # stand about the space's.
        for space in range(2**25 - 300, 2**25):
            dx, near = space - 1, math.isqrt(2 * space - 1)
            for dy in range(near - 1, near + 2):
                square = dx * dx + dy * dy
                self.assertEqual(square < space * space, square**0.5 < space)

    def test_past_it_the_square_is_exact_where_the_float_differs(self) -> None:
        # Two cuts (2^27, 2^14) apart, under a space of 2^27 + 1, whose
        # distance's float rounds up to the space.
        a = Rect(0, 0, 1, 1)
        b = Rect(1 + 2**27, 1 + 2**14, 2 + 2**27, 2 + 2**14)
        square, space = a.squared_distance(b), 2**27 + 1
        self.assertLess(square, space * space)
        self.assertFalse(square**0.5 < space)


class SquaredDistanceTest(unittest.TestCase):
    def test_at_the_spaces_about_every_distance(self) -> None:
        # Two unit squares (dx, dy) apart, for every offset below 300, at the
        # whole spaces on each side of their distance.
        a = Rect(0, 0, 1, 1)
        for dx in range(300):
            for dy in range(300):
                b = Rect(1 + dx, 1 + dy, 2 + dx, 2 + dy)
                square = a.squared_distance(b)
                root = math.isqrt(square)
                for space in (root, root + 1):
                    self.assertEqual(square < space * space, square**0.5 < space)

    def test_a_square_compares_as_the_float_distance_did(self) -> None:
        rng = random.Random(7)
        for _ in range(100_000):
            x, y = rng.randrange(-5000, 5000), rng.randrange(-5000, 5000)
            a = Rect(x, y, x + rng.randrange(1, 400), y + rng.randrange(1, 400))
            x, y = rng.randrange(-5000, 5000), rng.randrange(-5000, 5000)
            b = Rect(x, y, x + rng.randrange(1, 400), y + rng.randrange(1, 400))
            space = rng.randrange(0, 3000)
            square = a.squared_distance(b)
            self.assertEqual(square < space * space, square**0.5 < space)
            self.assertEqual(square >= space * space, square**0.5 >= space)


class ShapeTest(unittest.TestCase):
    def test_an_edge_past_64_bits_is_refused_first_of_left_bottom_right_top(
        self,
    ) -> None:
        # A pad at a point whose right edge stands at 2^63 - 1 nm, and a nm
        # past; whose left edge stands at -2^63 nm, and a nm past; and one
        # past on every side, whose left edge is refused first.
        pad = at("v", "p", Shape("m2", Rect(-10, -10, 10, 10), "x"), frozenset())
        most, least = 2**63 - 1, -(2**63)

        def at_point(x: int, y: int, f: Footprint = pad) -> Rect | str:
            try:
                return f.shape({"p.x": x, "p.y": y}).rect
            except LayoutError as error:
                return str(error)

        def past(side: str, edge: int) -> str:
            return (
                f"m2 (x) of v: its {side} edge at {edge} nm, past the 64 bits in which "
                "a shape holds its rectangle"
            )

        self.assertEqual(at_point(most - 10, 0), Rect(most - 20, -10, most, 10))
        self.assertEqual(at_point(most - 9, 0), past("right", most + 1))
        self.assertEqual(at_point(least + 10, 0), Rect(least, -10, least + 20, 10))
        self.assertEqual(at_point(least + 9, 0), past("left", least - 1))
        self.assertEqual(at_point(0, most - 9), past("top", most + 1))
        self.assertEqual(at_point(0, least + 9), past("bottom", least - 1))
        wide = Footprint(
            "v",
            "m2",
            "x",
            Expr("p.x", -(2**64)),
            Expr("p.y", -(2**64)),
            Expr("p.x", 2**64),
            Expr("p.y", 2**64),
        )
        self.assertEqual(at_point(0, 0, wide), past("left", -(2**64)))


if __name__ == "__main__":
    unittest.main()
