"""Tests for the shard-aware unittest main."""

from __future__ import annotations

import unittest

from tools.python.sharded_unittest import shard_tests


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

    def test_shards_partition_the_suite(self) -> None:
        shards = [
            _ids(shard_tests(_suite(), shard_count=4, shard_index=index))
            for index in range(4)
        ]
        self.assertEqual(sorted(sum(shards, [])), sorted(_ids(_suite())))
        self.assertEqual(shards[3], [])

    def test_rejects_invalid_coordinates(self) -> None:
        for count, index in ((0, 0), (2, 2), (2, -1)):
            with self.subTest(count=count, index=index):
                with self.assertRaises(ValueError):
                    shard_tests(_suite(), shard_count=count, shard_index=index)


if __name__ == "__main__":
    unittest.main()
