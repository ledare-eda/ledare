"""A unittest main that honors Bazel test sharding.

Bazel shards a test by setting ``TEST_TOTAL_SHARDS`` and ``TEST_SHARD_INDEX``,
and treats the runner as shard-aware only if it touches
``TEST_SHARD_STATUS_FILE``. ``unittest.main`` does neither, so every shard
would run every test. This runner deals whole ``TestCase`` classes to shards
round-robin in name order, so a class's ``setUpClass`` fixture is built in
exactly one shard. Name the classes so that expensive fixtures land in
different shards.
"""

from __future__ import annotations

import os
import sys
import unittest
from collections.abc import Iterator
from pathlib import Path


def _test_cases(suite: unittest.TestSuite) -> Iterator[unittest.TestCase]:
    for test in suite:
        if isinstance(test, unittest.TestSuite):
            yield from _test_cases(test)
        else:
            yield test


def shard_tests(
    suite: unittest.TestSuite, *, shard_count: int, shard_index: int
) -> unittest.TestSuite:
    """Return the tests of ``suite`` whose class falls in the given shard."""

    if shard_count <= 0 or not 0 <= shard_index < shard_count:
        raise ValueError("invalid test shard coordinates")
    cases = list(_test_cases(suite))
    names = sorted({type(case).__qualname__ for case in cases})
    selected = {
        name
        for position, name in enumerate(names)
        if position % shard_count == shard_index
    }
    return unittest.TestSuite(
        case for case in cases if type(case).__qualname__ in selected
    )


def main() -> None:
    """Run the ``__main__`` module's tests in this Bazel shard and exit."""

    status_file = os.environ.get("TEST_SHARD_STATUS_FILE")
    if status_file:
        Path(status_file).touch()
    suite = unittest.defaultTestLoader.loadTestsFromModule(sys.modules["__main__"])
    suite = shard_tests(
        suite,
        shard_count=int(os.environ.get("TEST_TOTAL_SHARDS", "1")),
        shard_index=int(os.environ.get("TEST_SHARD_INDEX", "0")),
    )
    # A shard may hold no class; unlike unittest.main, that is not a failure.
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    sys.exit(0 if result.wasSuccessful() else 1)


__all__ = ["main", "shard_tests"]
