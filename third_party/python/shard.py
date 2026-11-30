# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""A Bazel shard's share of an ordered list of a test's items.

Bazel shards a test by setting ``TEST_TOTAL_SHARDS`` and
``TEST_SHARD_INDEX``, and treats it as shard-aware only if it touches
``TEST_SHARD_STATUS_FILE``. A test that draws or runs many items deals
them round-robin to the shards (`Shard.select`), before evaluating any of
them: the golden tests' entries (ledare/layout/block_golden.py) and the
draws of tests that shard by their items.
"""

from __future__ import annotations

import os
from collections.abc import Iterable, Iterator
from dataclasses import dataclass
from itertools import islice
from pathlib import Path


@dataclass(frozen=True)
class Shard:
    """A Bazel shard's round-robin share of an ordered entry list."""

    count: int = 1
    index: int = 0

    def __post_init__(self) -> None:
        if self.count <= 0 or not 0 <= self.index < self.count:
            raise ValueError("invalid test shard coordinates")

    @classmethod
    def from_env(cls) -> Shard:
        """Read Bazel's coordinates and acknowledge support for sharding."""
        shard = cls(
            count=int(os.environ.get("TEST_TOTAL_SHARDS", "1")),
            index=int(os.environ.get("TEST_SHARD_INDEX", "0")),
        )
        status_file = os.environ.get("TEST_SHARD_STATUS_FILE")
        if status_file:
            Path(status_file).touch()
        return shard

    def select[T](self, entries: Iterable[T]) -> Iterator[T]:
        """Select entries before evaluating any expensive layout callbacks."""
        return islice(entries, self.index, None, self.count)
