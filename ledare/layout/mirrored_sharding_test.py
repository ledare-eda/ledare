"""The parity units partition the declared visits and construct only their slice.

Use the real discovered test bodies for shard assignment. Small non-divisible
corpora are compared with the original four generator loops, independently of
the slicing helper; real boundary probes retain the signed-64-bit sentinels.
"""

from __future__ import annotations

import contextlib
import io
import itertools
import os
import runpy
import tempfile
import unittest
from collections import Counter
from collections.abc import Iterator
from pathlib import Path
from typing import Any
from unittest import mock

from ledare.layout import mirrored_test as cases
from tools.python import sharded_unittest


def _legacy(
    kind: str, cohorts: dict[str, list[cases.Rect]]
) -> Iterator[tuple[Any, ...]]:
    """The original unsliced loops, on bounded corpora instead of 40M visits."""
    small, large, random = (cohorts[name] for name in ("small", "large", "random"))
    if kind == "pairs":
        yield from itertools.product(small, small)
        yield from itertools.product(large, large)
        yield from itertools.product(random, random)
    elif kind == "gaps":
        for a, b in itertools.product(small, small):
            for space in range(-1, 5):
                yield a, b, space
        for a, b in itertools.chain(
            itertools.product(large, large), itertools.product(random, random)
        ):
            for space in (cases._LOW, 0, 1, 2**53 + 2, cases._HIGH):
                yield a, b, space
    elif kind == "obstacles":
        for rect, other in itertools.product(small, small):
            for space, plate in itertools.product(range(3), (False, True)):
                obstacle = cases.Obstacle(
                    cases.Shape("m1", rect), space, not plate, plate
                )
                for least in range(3):
                    yield obstacle, other, least
        for rect, other in itertools.product(large, large):
            for space in (0, 2**31, cases._HIGH):
                yield cases.Obstacle(cases.Shape("m1", rect), space, True), other, space
    elif kind == "facings":
        edges = (("", 0), ("", 0))
        for (a, b), space in itertools.product(_legacy("pairs", cohorts), (0, 1, 2)):
            yield (cases.Facing(a, b, space, edges, edges),)
    else:
        raise AssertionError(kind)


REPRESENTATIVES = {
    "pairs": "geometry::Rect::union",
    "gaps": "geometry::Rect::facing_gap",
    "obstacles": "spacing::Obstacle::clears",
    "facings": "rows::facing::Facing::need",
}


def _suite() -> unittest.TestSuite:
    loader = unittest.defaultTestLoader
    return unittest.TestSuite(
        loader.loadTestsFromTestCase(cls)
        for cls in (cases.MirroredTest, cases.ParityTest)
    )


class MirroredShardingTest(unittest.TestCase):
    def test_ranges_partition_every_declared_outer_rectangle(self) -> None:
        self.assertEqual(
            {name: len(rects) for name, rects in cases.FAMILIES.items()},
            {"small": 36, "large": 1296, "random": 60},
        )
        totals: Counter[str] = Counter()
        for path, visits in cases.VISITS.items():
            units = [unit for unit in cases.UNITS if unit.path == path]
            self.assertTrue(units, path)
            # Classify paths independently of the generator dispatch. The six
            # reduced comparisons remain sliced even though they are cheap.
            method = path.removeprefix("geometry::Rect::")
            comparisons = {
                "overlaps",
                "contains",
                "meets",
                "touches",
                "Ord::cmp",
                "PartialOrd::partial_cmp",
            }
            if method in comparisons:
                sizes = dict.fromkeys(
                    (
                        "small",
                        "negative_i64",
                        "negative_float",
                        "positive_float",
                        "positive_i64",
                        "signed",
                        "wide",
                    ),
                    36,
                )
                if method == "touches":
                    sizes["random"] = 60
            elif method in {
                "union",
                "squared_distance",
                "distance",
                "holds_middle",
                "facing_gap",
            } or path in {
                "spacing::Obstacle::clears",
                "rows::facing::Facing::need",
                "rows::facing::Facing::faces",
            }:
                sizes = {"small": 36, "large": 1296, "random": 60}
                if path == "spacing::Obstacle::clears":
                    del sizes["random"]
            else:
                self.assertEqual(
                    [(u.family, u.start, u.stop) for u in units], [("whole", 0, 0)]
                )
                sizes = {}
            if sizes:
                self.assertEqual({u.family for u in units}, set(sizes))
                for family, size in sizes.items():
                    outers = [
                        i
                        for u in units
                        if u.family == family
                        for i in range(u.start, u.stop)
                    ]
                    self.assertEqual(outers, list(range(size)), (path, family))
            totals[path] = sum(unit.count for unit in units)
        self.assertEqual(dict(totals), cases.VISITS)
        self.assertEqual(sum(totals.values()), 30_536_979)
        self.assertEqual(len(totals), 74)

    def test_discovered_shards_partition_units_and_structural_tests_once(self) -> None:
        structural = unittest.defaultTestLoader.getTestCaseNames(cases.MirroredTest)
        self.assertEqual(len(structural), 10)
        for count in (1, 4, 6, 8):
            seen: Counter[cases.Unit] = Counter()
            checked: Counter[str] = Counter()

            def record(self: cases.ParityTest, unit: cases.Unit) -> None:
                seen[unit] += 1

            def structural_test(self: cases.MirroredTest) -> None:
                checked[self._testMethodName] += 1

            with self.subTest(shards=count), contextlib.ExitStack() as patches:
                patches.enter_context(
                    mock.patch.object(cases.ParityTest, "check_unit", record)
                )
                for name in structural:
                    patches.enter_context(
                        mock.patch.object(cases.MirroredTest, name, structural_test)
                    )
                for index in range(count):
                    result = unittest.TestResult()
                    sharded_unittest.shard_tests(
                        _suite(), shard_count=count, shard_index=index, by_test=True
                    ).run(result)
                    self.assertTrue(
                        result.wasSuccessful(), (result.errors, result.failures)
                    )
                self.assertEqual(seen, Counter({unit: 1 for unit in cases.UNITS}))
                self.assertEqual(checked, Counter({name: 1 for name in structural}))
                self.assertEqual(sum(seen.values()), len(cases.UNITS))

    def test_sliced_streams_equal_the_original_loops_on_nondivisible_corpora(
        self,
    ) -> None:
        cohorts = {
            "small": cases.SMALL[:17],
            "large": [*cases.LARGE[::40][:32], cases.LARGE[-1]],
            "random": cases.RANDOM[:19],
        }
        with mock.patch.object(cases, "FAMILIES", cohorts):
            units = cases._units()
            for kind, path in REPRESENTATIVES.items():
                with self.subTest(kind=kind):
                    actual = itertools.chain.from_iterable(
                        u.cases() for u in units if u.path == path
                    )
                    self.assertEqual(list(actual), list(_legacy(kind, cohorts)))

    def test_real_boundary_rows_keep_inner_order_and_sentinels(self) -> None:
        edges = (("", 0), ("", 0))
        for kind, path in REPRESENTATIVES.items():
            factory = cases.CASES[path][1]
            for family, rects in cases.FAMILIES.items():
                if kind == "obstacles" and family == "random":
                    continue
                for start in (0, 15, 16, len(rects) - 1):
                    with self.subTest(kind=kind, family=family, start=start):
                        found = list(factory(family, start, start + 1))
                        a = rects[start]
                        if kind == "pairs":
                            first, last, repeat = (a, rects[0]), (a, rects[-1]), 1
                        elif kind == "gaps":
                            first = (
                                a,
                                rects[0],
                                -1 if family == "small" else cases._LOW,
                            )
                            last = (
                                a,
                                rects[-1],
                                4 if family == "small" else cases._HIGH,
                            )
                            repeat = 6 if family == "small" else 5
                        elif kind == "obstacles":
                            first = (
                                cases.Obstacle(cases.Shape("m1", a), 0, True),
                                rects[0],
                                0,
                            )
                            last = (
                                (
                                    cases.Obstacle(
                                        cases.Shape("m1", a), 2, False, True
                                    ),
                                    rects[-1],
                                    2,
                                )
                                if family == "small"
                                else (
                                    cases.Obstacle(
                                        cases.Shape("m1", a), cases._HIGH, True
                                    ),
                                    rects[-1],
                                    cases._HIGH,
                                )
                            )
                            repeat = 18 if family == "small" else 3
                        else:
                            first = (cases.Facing(a, rects[0], 0, edges, edges),)
                            last = (cases.Facing(a, rects[-1], 2, edges, edges),)
                            repeat = 3
                        self.assertEqual((found[0], found[-1]), (first, last))
                        self.assertEqual(len(found), len(rects) * repeat)

    def test_late_slice_constructs_no_unassigned_outer_pairs(self) -> None:
        class Rectangles(list[cases.Rect]):
            reads = 0

            def __iter__(self) -> Iterator[cases.Rect]:
                for rect in super().__iter__():
                    self.reads += 1
                    yield rect

        for path in REPRESENTATIVES.values():
            rects = Rectangles(cases.LARGE)
            with (
                self.subTest(path=path),
                mock.patch.dict(cases.FAMILIES, {"large": rects}),
                mock.patch.object(cases, "LARGE", rects),
            ):
                found = list(cases.CASES[path][1]("large", 1295, 1296))
                self.assertGreaterEqual(len(found), 1296)
                # One complete traversal can supply the inner rectangles.
                # Enumerating an unsliced outer product before discarding its
                # prefix would traverse this corpus again. This bound allows
                # indexed or streaming implementations, not just product().
                self.assertLessEqual(rects.reads, 1296)

    def test_missing_registry_cases_or_counts_fail_before_selection(self) -> None:
        path = next(iter(cases.CASES))
        for name in ("CASES", "VISITS"):
            value = {
                key: value for key, value in getattr(cases, name).items() if key != path
            }
            with self.subTest(missing=name), mock.patch.object(cases, name, value):
                with self.assertRaisesRegex(AssertionError, "inventory differs"):
                    cases._units()
        with mock.patch.object(cases, "_copies", return_value=cases._copies()[1:]):
            with self.assertRaisesRegex(AssertionError, "inventory differs"):
                cases._units()

    def test_named_selection_unknown_names_status_and_failure_diagnostics(self) -> None:
        unit = next(
            u
            for u in cases.UNITS
            if u.path == REPRESENTATIVES["pairs"] and u.family == "small"
        )
        name = "ParityTest." + unit.name
        selected: list[cases.Unit] = []
        for selection, index, status, expected in (
            (name, 0, 0, [unit]),
            (name, 1, 0, []),
            (name + "_unknown", 0, 1, []),
        ):
            selected.clear()
            with (
                self.subTest(selection=selection, shard=index),
                tempfile.TemporaryDirectory() as directory,
                mock.patch.dict(
                    os.environ,
                    {
                        "TEST_TOTAL_SHARDS": "4",
                        "TEST_SHARD_INDEX": str(index),
                        "TEST_SHARD_STATUS_FILE": str(Path(directory) / "status"),
                    },
                ),
                mock.patch.object(
                    cases.ParityTest,
                    "check_unit",
                    lambda self, unit: selected.append(unit),
                ),
                contextlib.redirect_stderr(io.StringIO()) as output,
            ):
                with self.assertRaises(SystemExit) as stopped:
                    sharded_unittest.main(
                        module=cases, argv=["test", selection], by_test=True
                    )
                self.assertEqual(stopped.exception.code, status)
                self.assertEqual(selected, expected)
                self.assertTrue((Path(directory) / "status").exists())
                if expected or status:
                    for part in selection.split("."):
                        self.assertIn(part, output.getvalue())
        with mock.patch.object(cases, "_call", return_value=None):
            result = unittest.TestResult()
            cases.ParityTest(unit.name).run(result)
        self.assertEqual(len(result.failures), 1)
        self.assertIn(
            f"{unit.path}, small, outer [0:16), case 0", result.failures[0][1]
        )

    def test_entry_point_shards_by_test_and_each_unit_checks_its_count(self) -> None:
        with mock.patch.object(sharded_unittest, "main") as main:
            assert cases.__file__ is not None
            runpy.run_path(cases.__file__, run_name="__main__")
        main.assert_called_once_with(by_test=True)
        with mock.patch.object(cases.Unit, "cases", return_value=iter(())):
            result = unittest.TestResult()
            cases.ParityTest(cases.UNITS[0].name).run(result)
        self.assertEqual(len(result.failures), 1)


if __name__ == "__main__":
    unittest.main()
