# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Tests for the shard-aware unittest main."""

from __future__ import annotations

import contextlib
import io
import os
import unittest
from types import ModuleType
from unittest import mock

from third_party.python.sharded_unittest import main, shard_tests


class _Alpha(unittest.TestCase):
    def test_one(self) -> None:
        pass

    def test_two(self) -> None:
        pass


class _Beta(unittest.TestCase):
    def test_one(self) -> None:
        pass


class _Gamma(unittest.TestCase):
    def test_one(self) -> None:
        pass


def _suite() -> unittest.TestSuite:
    loader = unittest.defaultTestLoader
    return unittest.TestSuite(
        loader.loadTestsFromTestCase(case) for case in (_Gamma, _Alpha, _Beta)
    )


def _ids(suite: unittest.TestSuite) -> list[str]:
    ids: list[str] = []
    for test in suite:
        if isinstance(test, unittest.TestSuite):
            ids.extend(_ids(test))
        else:
            assert isinstance(test, unittest.TestCase)
            ids.append(f"{type(test).__name__}.{test._testMethodName}")
    return ids


def _cases(suite: unittest.TestSuite) -> list[unittest.TestCase]:
    cases: list[unittest.TestCase] = []
    for test in suite:
        if isinstance(test, unittest.TestSuite):
            cases.extend(_cases(test))
        else:
            assert isinstance(test, unittest.TestCase)
            cases.append(test)
    return cases


def _same(module: str) -> type[unittest.TestCase]:
    """A class named ``Same`` of ``module``."""

    def test_one(self: unittest.TestCase) -> None:
        pass

    return type(
        "Same", (unittest.TestCase,), {"__module__": module, "test_one": test_one}
    )


ran: list[str] = []


class _Recorded:
    def test_one(self) -> None:
        ran.append("test_one")

    def test_two(self) -> None:
        ran.append("test_two")


def _main(argv: list[str], shards: int = 1, index: int = 0) -> int:
    """Run ``main`` on a module of ``_Recorded`` and return its exit status."""

    module = ModuleType("recorded")
    module.__dict__["Recorded"] = type(
        "Recorded", (_Recorded, unittest.TestCase), {"__module__": "recorded"}
    )
    ran.clear()
    environment = {"TEST_TOTAL_SHARDS": str(shards), "TEST_SHARD_INDEX": str(index)}
    with (
        mock.patch.dict(os.environ, environment),
        contextlib.redirect_stderr(io.StringIO()),
    ):
        os.environ.pop("TEST_SHARD_STATUS_FILE", None)
        try:
            main(by_test=True, module=module, argv=["test", *argv])
        except SystemExit as stopped:
            assert isinstance(stopped.code, int)
            return stopped.code
    raise AssertionError("main did not exit")


class ShardTestsTest(unittest.TestCase):
    def test_shards_deal_whole_classes_in_name_order(self) -> None:
        self.assertEqual(
            _ids(shard_tests(_suite(), shard_count=2, shard_index=0)),
            ["_Gamma.test_one", "_Alpha.test_one", "_Alpha.test_two"],
        )
        self.assertEqual(
            _ids(shard_tests(_suite(), shard_count=2, shard_index=1)),
            ["_Beta.test_one"],
        )

    def test_shards_deal_tests_in_name_order_by_test(self) -> None:
        self.assertEqual(
            _ids(shard_tests(_suite(), shard_count=2, shard_index=0, by_test=True)),
            ["_Alpha.test_one", "_Beta.test_one"],
        )
        self.assertEqual(
            _ids(shard_tests(_suite(), shard_count=2, shard_index=1, by_test=True)),
            ["_Gamma.test_one", "_Alpha.test_two"],
        )

    def test_shards_partition_the_suite(self) -> None:
        shards = [
            _ids(shard_tests(_suite(), shard_count=4, shard_index=index))
            for index in range(4)
        ]
        self.assertEqual(sorted(sum(shards, [])), sorted(_ids(_suite())))
        self.assertEqual(shards[3], [])

    def test_shards_partition_the_suite_by_test(self) -> None:
        shards = [
            _ids(shard_tests(_suite(), shard_count=5, shard_index=index, by_test=True))
            for index in range(5)
        ]
        self.assertEqual(sorted(sum(shards, [])), sorted(_ids(_suite())))
        self.assertEqual(shards[4], [])

    def test_like_named_classes_of_two_modules_are_dealt_apart(self) -> None:
        loader = unittest.defaultTestLoader
        suite = unittest.TestSuite(
            loader.loadTestsFromTestCase(_same(module)) for module in ("a", "b")
        )
        for by_test in (False, True):
            with self.subTest(by_test=by_test):
                shards = [
                    shard_tests(
                        suite, shard_count=2, shard_index=index, by_test=by_test
                    )
                    for index in range(2)
                ]
                self.assertEqual(
                    [[case.id() for case in _cases(shard)] for shard in shards],
                    [["a.Same.test_one"], ["b.Same.test_one"]],
                )

    def test_rejects_invalid_coordinates(self) -> None:
        for count, index in ((0, 0), (2, 2), (2, -1)):
            with self.subTest(count=count, index=index):
                with self.assertRaises(ValueError):
                    shard_tests(_suite(), shard_count=count, shard_index=index)


class MainTest(unittest.TestCase):
    def test_runs_the_whole_module_without_names(self) -> None:
        self.assertEqual(_main([]), 0)
        self.assertEqual(ran, ["test_one", "test_two"])

    def test_runs_only_a_named_test(self) -> None:
        self.assertEqual(_main(["Recorded.test_two"]), 0)
        self.assertEqual(ran, ["test_two"])

    def test_deals_the_named_tests_alone_to_the_shards(self) -> None:
        # Without names, test_two would fall in the second shard.
        self.assertEqual(_main(["Recorded.test_two"], shards=2, index=0), 0)
        self.assertEqual(ran, ["test_two"])
        self.assertEqual(_main(["Recorded.test_two"], shards=2, index=1), 0)
        self.assertEqual(ran, [])
        self.assertEqual(_main([], shards=2, index=1), 0)
        self.assertEqual(ran, ["test_two"])

    def test_an_unknown_name_fails(self) -> None:
        self.assertEqual(_main(["Recorded.test_three"]), 1)
        self.assertEqual(ran, [])


if __name__ == "__main__":
    unittest.main()
