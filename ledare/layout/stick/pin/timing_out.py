# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A process of a `<block>_stick_pin` run's, picked by its arguments, that
times out at its deadline, for the tests of a run stopped at its deadline
(drawn_stick_pin_test.py, cut_stick_pin_test.py), whatever the machine's
load.

A real deadline of a millisecond can't pick the process that it stops.
`subprocess.Popen.communicate` raises `TimeoutExpired` where it finds the
deadline passed when it looks at the clock, after each wait on the
process's pipes. A process can finish before `communicate` starts its
clock; or `communicate` can read the pipes' ends after its last look at
the clock, and `wait` then find the process exited. Either way it returns
as finished, and a later process is the one stopped."""

from __future__ import annotations

import contextlib
import os
import subprocess
import sys
import weakref
from collections.abc import Callable, Iterator
from typing import Any
from unittest import mock

# What a picked process runs instead: it waits for a signal, so that it is
# still running when the run stops it.
_WAITING = [sys.executable, "-c", "import signal; signal.pause()"]


@contextlib.contextmanager
def timing_out(
    picked: Callable[[list[str]], bool],
) -> Iterator[list[float | None]]:
    """Each process whose arguments `picked` picks started as a stand-in
    that runs until it is killed, and timing out at once at the deadline
    that it is given (`communicate`'s timeout, `stick_diagram.bounded`'s),
    a `subprocess.TimeoutExpired`, so that `bounded` stops it, with its
    group, as at its deadline, while it runs: the deadlines that the
    picked processes were given, in order. Every other process runs to its
    end without its deadline, so that the machine's load can't decide
    which process times out."""
    given: list[float | None] = []
    # The stand-ins started, until their first wait: a process whose start
    # fails is none of them.
    standing: weakref.WeakSet[subprocess.Popen[str]] = weakref.WeakSet()
    start = subprocess.Popen.__init__
    communicate = subprocess.Popen.communicate

    def starting(
        process: subprocess.Popen[str], args: Any, *rest: Any, **named: Any
    ) -> None:
        stands = isinstance(args, list) and picked([os.fsdecode(a) for a in args])
        start(process, _WAITING if stands else args, *rest, **named)
        if stands:
            standing.add(process)

    def timed(
        process: subprocess.Popen[str],
        input: str | None = None,
        timeout: float | None = None,
    ) -> tuple[str, str]:
        # A stand-in times out at its first wait, and its stop's wait, with
        # no deadline, reads it to its end.
        if process in standing:
            standing.discard(process)
            given.append(timeout)
            raise subprocess.TimeoutExpired(process.args, timeout or 0.0)
        return communicate(process, input, None)

    with (
        mock.patch.object(subprocess.Popen, "__init__", starting),
        mock.patch.object(subprocess.Popen, "communicate", timed),
    ):
        yield given
