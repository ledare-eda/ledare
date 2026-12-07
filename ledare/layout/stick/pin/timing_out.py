# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A process of a `<block>_stick_pin` run's, picked by its arguments, that
times out at its deadline at once, for the tests of a run stopped at its
deadline (drawn_stick_pin_test.py, cut_stick_pin_test.py).

A real deadline of a millisecond can't pick the process that it stops:
under load, `subprocess.Popen.communicate` can come back from a wait past
the timeout with the whole output of a process that finished meanwhile,
and return it without looking at the clock again, so that a later process
is the one stopped."""

from __future__ import annotations

import contextlib
import os
import subprocess
from collections.abc import Callable, Iterator
from unittest import mock


@contextlib.contextmanager
def timing_out(picked: Callable[[list[str]], bool]) -> Iterator[list[float]]:
    """Each process started with a deadline (`stick_diagram.bounded`'s,
    `communicate`'s timeout) whose arguments `picked` picks timing out at
    it at once, a `subprocess.TimeoutExpired`, after it has started, so
    that `bounded` stops it, with every process that it started, as at its
    deadline: the deadlines that the picked processes were given, in
    order. Every other process runs as it would."""
    given: list[float] = []
    communicate = subprocess.Popen.communicate

    def timed(
        process: subprocess.Popen[str],
        input: str | None = None,
        timeout: float | None = None,
    ) -> tuple[str, str]:
        argv = process.args
        if (
            timeout is not None
            and isinstance(argv, list)
            and picked([os.fsdecode(a) for a in argv])
        ):
            given.append(timeout)
            raise subprocess.TimeoutExpired(argv, timeout)
        return communicate(process, input, timeout)

    with mock.patch.object(subprocess.Popen, "communicate", timed):
        yield given
