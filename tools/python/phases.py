"""The phases of an action's work, which timeout.py reports when the action
exceeds its deadline: it names a file in the action's environment
(ENVIRONMENT), and `phase` appends a line to it as each phase starts and
ends, `+<time> <name>` and `-<time> <name>`. Outside such an action,
`phase` does nothing."""

from __future__ import annotations

import os
import time
from collections.abc import Iterator, Sequence
from contextlib import contextmanager

ENVIRONMENT = "ACTION_PHASES"


@contextmanager
def phase(name: str) -> Iterator[None]:
    """Mark the work within as the phase ``name``, which may hold others."""
    path = os.environ.get(ENVIRONMENT)
    if not path:
        yield
        return
    _append(path, "+", name)
    try:
        yield
    finally:
        _append(path, "-", name)


def _append(path: str, mark: str, name: str) -> None:
    # A record for a report: an action mustn't fail for want of it.
    try:
        with open(path, "a", encoding="utf-8") as file:
            file.write(f"{mark}{time.time():.3f} {name}\n")
    except OSError:
        pass


def report(lines: Sequence[str], now: float) -> list[str]:
    """The phases that ``lines`` record, in the order they started, each
    indented under those it ran within, with how long it ran, or has run
    by ``now`` if it hadn't ended."""
    started: list[tuple[str, float, int]] = []
    ended: dict[int, float] = {}
    running: list[int] = []
    for line in lines:
        mark, rest = line[:1], line[1:].rstrip("\n")
        at, _, name = rest.partition(" ")
        try:
            float(at)
        except ValueError:
            continue  # cut short where the deadline stopped its writer
        if mark == "+":
            started.append((name, float(at), len(running)))
            running.append(len(started) - 1)
        elif mark == "-":
            # The latest open phase of that name, as phases on threads
            # may interleave.
            for k in reversed(running):
                if started[k][0] == name:
                    ended[k] = float(at)
                    running.remove(k)
                    break
    out: list[str] = []
    for k, (name, at, level) in enumerate(started):
        end = ended.get(k)
        took = f"{(end if end is not None else now) - at:.0f} s"
        still = ", still running" if end is None else ""
        out.append("  " * (level + 1) + f"{name}: {took}{still}")
    return out
