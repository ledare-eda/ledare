# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Bounded condition evaluation for specs and explicitly parallel sweeps.

Bazel tests use one worker by default; parallel_py_test sets a larger worker
limit together with its CPU reservation. Standalone callers, including
sweeps, can set LEDARE_WORKERS. Nested evaluations share that limit by
running in their caller's worker rather than starting another pool.
"""

from __future__ import annotations

import contextvars
import os
from collections.abc import Callable, Sequence
from concurrent.futures import ThreadPoolExecutor
from typing import TypeVar

T = TypeVar("T")
R = TypeVar("R")

_in_pool: contextvars.ContextVar[bool] = contextvars.ContextVar(
    "ledare_in_pool", default=False
)


def worker_limit() -> int:
    """The worker budget available to an evaluation in this context: one
    within an existing pool, otherwise the configured budget."""
    workers = int(os.environ.get("LEDARE_WORKERS", "1"))
    if workers < 1:
        raise ValueError("LEDARE_WORKERS must be positive")
    return 1 if _in_pool.get() else workers


def map_conditions(function: Callable[[T], R], items: Sequence[T]) -> list[R]:
    """Map in order, isolating each call's context and bounding nested work.

    With one item the caller stays outside a pool, so an inner Monte Carlo
    or gradient evaluation can use the configured workers itself.
    """
    workers = worker_limit()
    if workers == 1 or len(items) <= 1:
        return [contextvars.copy_context().run(function, item) for item in items]

    def evaluate(item: T) -> R:
        _in_pool.set(True)
        return function(item)

    def in_context(context: contextvars.Context, item: T) -> R:
        result: R = context.run(evaluate, item)
        return result

    with ThreadPoolExecutor(max_workers=workers) as pool:
        futures = [
            pool.submit(in_context, contextvars.copy_context(), item) for item in items
        ]
        return [future.result() for future in futures]
