"""Finite coverage proof for the six comparison grids, independent of slicing.

The source argument for each Rust method is in decisions/layout_library.md,
"Only Rect's overlaps, ...". These checks establish its finite premises and
guard representation errors that the order argument alone would not exclude.
No large two-dimensional Cartesian grid is generated here.
"""

from __future__ import annotations

import itertools
import unittest
from collections import Counter
from collections.abc import Callable

from ledare.layout import mirrored_test as cases

# Independently named interval relations: (a0, a1, b0, b1), valid nonempty
# intervals. The endpoint comparisons determine exactly one of these thirteen.
ORDERS = {
    "before": (0, 1, 2, 3),
    "meets": (0, 1, 1, 2),
    "overlaps": (0, 2, 1, 3),
    "starts": (0, 1, 0, 2),
    "during": (1, 2, 0, 3),
    "finishes": (1, 2, 0, 2),
    "equal": (0, 1, 0, 1),
    "after": (2, 3, 0, 1),
    "met_by": (1, 2, 0, 1),
    "overlapped_by": (1, 3, 0, 2),
    "started_by": (0, 2, 0, 1),
    "contains": (0, 3, 1, 2),
    "finished_by": (0, 2, 1, 2),
}
METHODS = (
    "overlaps",
    "contains",
    "meets",
    "touches",
    "Ord::cmp",
    "PartialOrd::partial_cmp",
)


def _rank(values: tuple[int, ...]) -> tuple[int, ...]:
    distinct = sorted(set(values))
    return tuple(distinct.index(value) for value in values)


def _classes(a: cases.Rect, b: cases.Rect) -> tuple[tuple[int, ...], tuple[int, ...]]:
    return _rank((a.x0, a.x1, b.x0, b.x1)), _rank((a.y0, a.y1, b.y0, b.y1))


def _mutant(
    method: str, a: cases.Rect, b: cases.Rect, convert: Callable[[int], int | float]
) -> bool | int:
    """Deliberately lossy comparisons, without constructing invalid Rects."""
    left, right = (tuple(map(convert, cases._corners(r))) for r in (a, b))
    x0, y0, x1, y1 = left
    u0, v0, u1, v1 = right
    if method == "overlaps":
        return x0 < u1 and u0 < x1 and y0 < v1 and v0 < y1
    if method == "contains":
        return x0 <= u0 and y0 <= v0 and u1 <= x1 and v1 <= y1
    if method == "meets":
        return x0 <= u1 and u0 <= x1 and y0 <= v1 and v0 <= y1
    if method == "touches":
        x, y = min(x1, u1) - max(x0, u0), min(y1, v1) - max(y0, v0)
        return x >= 0 and y >= 0 and (x > 0 or y > 0)
    return (left > right) - (left < right)


class MirroredComparisonTest(unittest.TestCase):
    def test_thirteen_interval_orders_exhaust_the_weak_orders(self) -> None:
        # Enumerate ordered endpoint blocks, not rectangle generators: each
        # nonempty interval imposes a0<a1 and b0<b1, with at most four blocks.
        found = {
            values
            for values in itertools.product(range(4), repeat=4)
            if values[0] < values[1]
            and values[2] < values[3]
            and set(values) == set(range(max(values) + 1))
        }
        self.assertEqual(found, set(ORDERS.values()))
        self.assertEqual(len(found), 13)
        intervals = list(itertools.combinations(cases.EDGES, 2))
        old = {_rank((*a, *b)) for a, b in itertools.product(intervals, repeat=2)}
        self.assertEqual(old, found)  # 1,296 old one-axis pairs, not 1.68M Rect pairs.
        # All six endpoint comparisons, including equality, survive ranking.
        for a, b in itertools.product(intervals, repeat=2):
            endpoints = (*a, *b)
            ranks = _rank(endpoints)
            for i, j in itertools.combinations(range(4), 2):
                self.assertEqual(
                    (endpoints[i] > endpoints[j]) - (endpoints[i] < endpoints[j]),
                    (ranks[i] > ranks[j]) - (ranks[i] < ranks[j]),
                )

    def test_every_small_pair_and_all_169_axis_classes_remain(self) -> None:
        expected = list(itertools.product(cases.SMALL, repeat=2))
        self.assertEqual(len(expected), 1296)
        self.assertEqual(len(set(expected)), 1296)
        classes = set(itertools.product(ORDERS.values(), repeat=2))
        self.assertEqual({_classes(a, b) for a, b in expected}, classes)
        self.assertEqual(len(classes), 169)
        for method in METHODS:
            path = "geometry::Rect::" + method
            actual = itertools.chain.from_iterable(
                u.cases() for u in cases.UNITS if u.path == path and u.family == "small"
            )
            self.assertEqual(list(actual), expected, method)

    def test_conversion_families_lift_every_small_pattern(self) -> None:
        low, high, exact = -(1 << 63), (1 << 63) - 1, 1 << 53
        # Pin why these values matter independently of the family constructor.
        self.assertEqual(
            cases.COMPARISON_COORDINATES,
            {
                "negative_i64": list(range(low, low + 4)),
                "negative_float": list(range(-exact - 2, -exact + 2)),
                "positive_float": list(range(exact - 1, exact + 3)),
                "positive_i64": list(range(high - 3, high + 1)),
                "signed": [-2, -1, 0, 1],
                "wide": [low, low + 1, high - 1, high],
            },
        )
        self.assertEqual(
            set(cases.COMPARISON_FAMILIES), {"small", *cases.COMPARISON_COORDINATES}
        )
        expected_classes = set(itertools.product(ORDERS.values(), repeat=2))
        for family, coords in cases.COMPARISON_COORDINATES.items():
            lifted = [
                cases.Rect(*(coords[v] for v in cases._corners(r))) for r in cases.SMALL
            ]
            self.assertEqual(cases.COMPARISON_FAMILIES[family], lifted)
            expected = list(itertools.product(lifted, repeat=2))
            self.assertEqual({_classes(a, b) for a, b in expected}, expected_classes)
            for method in METHODS:
                path = "geometry::Rect::" + method
                actual = itertools.chain.from_iterable(
                    u.cases()
                    for u in cases.UNITS
                    if u.path == path and u.family == family
                )
                self.assertEqual(list(actual), expected, (method, family))

    def test_each_native_comparison_preserves_independent_axis_lifts(self) -> None:
        corpora = list(cases.COMPARISON_COORDINATES.values())
        for x, y in itertools.product(ORDERS.values(), repeat=2):
            a, b = (
                cases.Rect(x[0], y[0], x[1], y[1]),
                cases.Rect(x[2], y[2], x[3], y[3]),
            )
            # Different maps on x and y also check lexicographic ordering's
            # first unequal field; no cross-axis comparison may enter it.
            for xs, ys in zip(corpora, corpora[1:] + corpora[:1], strict=True):
                lifted = tuple(
                    cases.Rect(xs[r.x0], ys[r.y0], xs[r.x1], ys[r.y1]) for r in (a, b)
                )
                for method in METHODS:
                    path = "geometry::Rect::" + method
                    with self.subTest(method=method, x=x, y=y, xs=xs, ys=ys):
                        cases.CASES[path][2](a, b, cases._call(path, lifted))

    def test_retained_cases_reject_lossy_conversion_mutants(self) -> None:
        conversions: dict[str, Callable[[int], int | float]] = {
            "float": float,
            "unsigned_i64": lambda v: v % (1 << 64),
            "signed_i32": lambda v: (v + (1 << 31)) % (1 << 32) - (1 << 31),
        }
        for method, (label, convert) in itertools.product(METHODS, conversions.items()):
            path = "geometry::Rect::" + method
            check = cases.CASES[path][2]
            found = False
            for a, b in cases.CASES[path][1]():
                try:
                    check(a, b, _mutant(method, a, b, convert))
                except AssertionError:
                    found = True
                    break
            self.assertTrue(found, (method, label))

    def test_touches_keeps_random_arithmetic_and_rejects_i64_subtraction(self) -> None:
        path = "geometry::Rect::touches"
        random = list(
            itertools.chain.from_iterable(
                u.cases()
                for u in cases.UNITS
                if u.path == path and u.family == "random"
            )
        )
        self.assertEqual(random, list(itertools.product(cases.RANDOM[:60], repeat=2)))
        self.assertEqual(len(random), 3600)
        check = cases.CASES[path][2]
        caught = False
        for a, b in cases._touching_pairs("wide"):
            spans = (
                min(a.x1, b.x1) - max(a.x0, b.x0),
                min(a.y1, b.y1) - max(a.y0, b.y0),
            )
            x, y = ((v + (1 << 63)) % (1 << 64) - (1 << 63) for v in spans)
            try:
                check(a, b, x >= 0 and y >= 0 and (x > 0 or y > 0))
            except AssertionError:
                caught = True
                break
        self.assertTrue(caught)

    def test_comparison_counts_and_complete_disjoint_slice_inventory(self) -> None:
        for method in METHODS:
            path = "geometry::Rect::" + method
            visits = 12672 if method == "touches" else 9072
            self.assertEqual(cases.VISITS[path], visits)
            units = [u for u in cases.UNITS if u.path == path]
            self.assertEqual(sum(u.count for u in units), visits)
            for family in {u.family for u in units}:
                # Count actual generated inputs in these bounded families,
                # independently of the unit's declared multiplicity.
                selected = [u for u in units if u.family == family]
                actual = Counter(
                    itertools.chain.from_iterable(u.cases() for u in selected)
                )
                expected = 3600 if family == "random" else 1296
                self.assertEqual(sum(actual.values()), expected)
                self.assertEqual(set(actual.values()), {1}, (method, family))


if __name__ == "__main__":
    unittest.main()
