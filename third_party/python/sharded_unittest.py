# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""A unittest main that honors Bazel test sharding.

Bazel shards a test by setting ``TEST_TOTAL_SHARDS`` and ``TEST_SHARD_INDEX``,
and treats the runner as shard-aware only if it touches
``TEST_SHARD_STATUS_FILE``. ``unittest.main`` does neither, so every shard
would run every test. This runner deals whole ``TestCase`` classes to shards
round-robin in name order, so a class's ``setUpClass`` fixture is built in
exactly one shard. Name the classes so that expensive fixtures land in
different shards. A module whose classes build no class fixture can deal its
tests one by one instead, in name order, so that one class's many tests
spread over the shards.

The command line selects tests as ``unittest.main``'s does, such as
``--test_arg=OwnTest.test_df13``, before they are dealt; an unknown name
fails.
"""

from __future__ import annotations

import os
import sys
import unittest
from collections.abc import Iterator
from pathlib import Path
from types import ModuleType


def _test_cases(suite: unittest.TestSuite) -> Iterator[unittest.TestCase]:
    for test in suite:
        if isinstance(test, unittest.TestSuite):
            yield from _test_cases(test)
        else:
            yield test


def _name(case: unittest.TestCase, by_test: bool) -> str:
    if by_test:
        return case.id()
    return f"{type(case).__module__}.{type(case).__qualname__}"


def shard_tests(
    suite: unittest.TestSuite,
    *,
    shard_count: int,
    shard_index: int,
    by_test: bool = False,
) -> unittest.TestSuite:
    """Return the tests of ``suite`` whose class falls in the given shard, or,
    with ``by_test``, the tests that fall in it themselves.

    Classes are named with their module, and tests by ``TestCase.id``, so
    that like-named classes of two modules are dealt apart. Instances of one
    class that run the same method share its name, and so a shard."""

    if shard_count <= 0 or not 0 <= shard_index < shard_count:
        raise ValueError("invalid test shard coordinates")
    cases = list(_test_cases(suite))
    names = sorted({_name(case, by_test) for case in cases})
    selected = {
        name
        for position, name in enumerate(names)
        if position % shard_count == shard_index
    }
    return unittest.TestSuite(
        case for case in cases if _name(case, by_test) in selected
    )


class _Program(unittest.TestProgram):
    """``unittest.main``'s command line, whose selected tests are sharded."""

    def __init__(
        self, module: str | ModuleType, argv: list[str] | None, by_test: bool
    ) -> None:
        self._by_test = by_test
        super().__init__(module=module, argv=argv, exit=False, verbosity=2)

    def createTests(
        self, from_discovery: bool = False, Loader: unittest.TestLoader | None = None
    ) -> None:
        super().createTests(from_discovery, Loader)
        assert isinstance(self.test, unittest.TestSuite)
        self.test = shard_tests(
            self.test,
            shard_count=int(os.environ.get("TEST_TOTAL_SHARDS", "1")),
            shard_index=int(os.environ.get("TEST_SHARD_INDEX", "0")),
            by_test=self._by_test,
        )


def main(
    *,
    by_test: bool = False,
    module: str | ModuleType = "__main__",
    argv: list[str] | None = None,
) -> None:
    """Run the module's tests in this Bazel shard and exit.

    The tests are those that ``argv`` (``sys.argv`` by default) names, or
    all of the module's. With ``by_test``, deal tests rather than classes to
    the shards, which builds a class's ``setUpClass`` fixture in each shard
    that runs one of its tests."""

    status_file = os.environ.get("TEST_SHARD_STATUS_FILE")
    if status_file:
        Path(status_file).touch()
    program = _Program(module, argv, by_test)
    # A shard may hold no test; unlike unittest.main, that is not a failure.
    sys.exit(0 if program.result.wasSuccessful() else 1)


__all__ = ["main", "shard_tests"]
