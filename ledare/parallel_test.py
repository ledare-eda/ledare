# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Worker limits, nested evaluations and context isolation, without simulators."""

from __future__ import annotations

import contextvars
import os
import threading
import unittest
from unittest import mock

from ledare.parallel import map_conditions, worker_limit


class ParallelTest(unittest.TestCase):
    def test_rule_supplies_the_declared_worker_budget(self) -> None:
        # This target requests two CPUs through parallel_py_test, even when
        # .bazelrc's test_env or the invoking shell provides another value.
        self.assertEqual(os.environ["LEDARE_WORKERS"], "2")

    def test_default_is_serial_and_contexts_are_isolated(self) -> None:
        current = contextvars.ContextVar("current", default=-1)
        current.set(10)
        caller = threading.get_ident()

        def measure(value: int) -> int:
            self.assertEqual(threading.get_ident(), caller)
            self.assertEqual(current.get(), 10)
            current.set(value)
            return value * 2

        with mock.patch.dict(os.environ, {}, clear=True):
            self.assertEqual(map_conditions(measure, [3, 1, 2]), [6, 2, 4])
        self.assertEqual(current.get(), 10)

    def test_nested_evaluations_share_the_outer_workers(self) -> None:
        barrier = threading.Barrier(2, timeout=10)
        context = contextvars.ContextVar("context", default=-1)
        context.set(42)

        def outer(value: int) -> list[tuple[int, int]]:
            worker = threading.get_ident()
            self.assertEqual(worker_limit(), 1)
            self.assertEqual(context.get(), 42)

            def inner(index: int) -> tuple[int, int]:
                self.assertEqual(threading.get_ident(), worker)
                self.assertEqual(context.get(), 42)
                if index == 0:
                    barrier.wait()
                context.set(index)
                return value, index

            return map_conditions(inner, [0, 1, 2])

        with mock.patch.dict(os.environ, {"LEDARE_WORKERS": "2"}):
            self.assertEqual(worker_limit(), 2)
            self.assertEqual(
                map_conditions(outer, [0, 1]),
                [[(0, 0), (0, 1), (0, 2)], [(1, 0), (1, 1), (1, 2)]],
            )
        self.assertEqual(context.get(), 42)

    def test_a_single_outer_condition_allows_inner_parallelism(self) -> None:
        barrier = threading.Barrier(2, timeout=10)

        def measure(value: int) -> int:
            self.assertEqual(worker_limit(), 1)
            barrier.wait()
            return value

        with mock.patch.dict(os.environ, {"LEDARE_WORKERS": "2"}):
            self.assertEqual(
                map_conditions(lambda _: map_conditions(measure, [1, 2]), [0]),
                [[1, 2]],
            )

    def test_invalid_worker_counts_fail(self) -> None:
        for workers in ("0", "-1", "invalid"):
            with (
                self.subTest(workers=workers),
                mock.patch.dict(os.environ, {"LEDARE_WORKERS": workers}),
                self.assertRaises(ValueError),
            ):
                map_conditions(int, [1])


if __name__ == "__main__":
    unittest.main()
