# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Tests third_party/python/shard.py's `Shard`: Bazel's coordinates read and the
sharding acknowledged, every entry selected without them, and invalid
coordinates refused."""

import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from third_party.python.shard import Shard


class ShardTest(unittest.TestCase):
    def test_reads_bazel_coordinates_and_acknowledges_sharding(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            status = Path(directory) / "shard_status"
            with mock.patch.dict(
                os.environ,
                {
                    "TEST_TOTAL_SHARDS": "3",
                    "TEST_SHARD_INDEX": "1",
                    "TEST_SHARD_STATUS_FILE": str(status),
                },
            ):
                shard = Shard.from_env()
            self.assertTrue(status.is_file())
            self.assertEqual(list(shard.select(range(8))), [1, 4, 7])

    def test_without_bazel_coordinates_selects_every_entry(self) -> None:
        with mock.patch.dict(os.environ, clear=True):
            self.assertEqual(Shard.from_env(), Shard())
        self.assertEqual(list(Shard().select(range(4))), [0, 1, 2, 3])

    def test_rejects_invalid_coordinates(self) -> None:
        for count, index in ((0, 0), (2, -1), (2, 2)):
            with self.subTest(count=count, index=index):
                with self.assertRaisesRegex(ValueError, "invalid test shard"):
                    Shard(count, index)


if __name__ == "__main__":
    unittest.main()
