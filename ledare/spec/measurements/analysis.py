# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Measurements on simulation results, for benches."""

from __future__ import annotations

import math
from collections.abc import Sequence
from typing import Literal

import numpy as np
import numpy.typing as npt

ArrayLike = npt.ArrayLike


def db(value: ArrayLike) -> npt.NDArray[np.float64]:
    """Magnitude in decibels (20 log10 |value|)."""
    return 20 * np.log10(np.abs(np.asarray(value)))


def value_at(x: ArrayLike, y: ArrayLike, at: float) -> float:
    """y at x = `at`, interpolated linearly. x must be increasing."""
    return float(np.interp(at, np.asarray(x, dtype=float), np.real(np.asarray(y))))


def step_integrals(
    x: ArrayLike, y: ArrayLike, start: float, stop: float
) -> npt.NDArray[np.float64]:
    """The integral of y over each step of x from `start` to `stop`, by the
    trapezoidal rule, with y interpolated linearly at the ends, whose sum is
    `integral`: the steps are between `start`, each x between the two, and
    `stop`. x must be increasing."""
    xs = np.asarray(x, dtype=float)
    ys = np.real(np.asarray(y)).astype(float)
    inside = (xs > start) & (xs < stop)
    points = np.concatenate([[start], xs[inside], [stop]])
    values = np.concatenate(
        [[np.interp(start, xs, ys)], ys[inside], [np.interp(stop, xs, ys)]]
    )
    return np.diff(points) * (values[1:] + values[:-1]) / 2


def integral(x: ArrayLike, y: ArrayLike, start: float, stop: float) -> float:
    """The integral of y over x from `start` to `stop`, by the trapezoidal
    rule, with y interpolated linearly at the ends: a supply's charge from
    its current over a cycle of a transient, say. x must be increasing."""
    return float(np.sum(step_integrals(x, y, start, stop)))


def driven_charges(
    t: ArrayLike, current: ArrayLike, start: float, stop: float
) -> npt.NDArray[np.float64]:
    """The charge that a driver's supply gives over each time step of a
    transient from `start` to `stop` (`step_integrals`' steps), of the
    `current` that the driver drives into the circuit: each step's charge
    where it is more than 0, and nothing where the circuit gives charge
    back, which the driver returns to ground.

    It takes each step's charge, not each sample's current, where that is
    more than 0. A transient's trapezoidal rule may ring after an ideal
    edge: the current's samples then alternate about its value from step to
    step, which cancels within each step's charge, where the samples more
    than 0 alone would add half of the ringing's amplitude.
    """
    return np.maximum(step_integrals(t, current, start, stop), 0.0)


def crossings(
    x: ArrayLike,
    y: ArrayLike,
    level: float,
    direction: Literal["rising", "falling", "either"] = "either",
) -> list[float]:
    """The x values where y crosses `level`, interpolated linearly."""
    xs = np.asarray(x, dtype=float)
    ys = np.real(np.asarray(y)) - level
    result: list[float] = []
    for i in range(len(ys) - 1):
        a, b = ys[i], ys[i + 1]
        rising = a < 0 <= b
        falling = a > 0 >= b
        if (rising and direction != "falling") or (falling and direction != "rising"):
            fraction = 0.0 if a == b else a / (a - b)
            result.append(float(xs[i] + fraction * (xs[i + 1] - xs[i])))
    return result


def crossing(
    x: ArrayLike,
    y: ArrayLike,
    level: float,
    direction: Literal["rising", "falling", "either"] = "either",
) -> float:
    """The first x where y crosses `level`. Raises ValueError if it never does."""
    found = crossings(x, y, level, direction)
    if not found:
        raise ValueError(f"the signal never crosses {level:g} ({direction})")
    return found[0]


def regeneration_offset(
    t: ArrayLike,
    outputs: ArrayLike,
    starts: Sequence[float],
    inputs: Sequence[float],
    level: float,
    window: float,
) -> float:
    """A latch's input-referred offset from where its regeneration starts,
    which resolves far smaller changes than a search over its decisions
    can.

    `outputs` is the difference between the latch's outputs over cycles
    that start at `starts` (each at the clock's edge that starts the
    latch), whose input differences are `inputs`. While the outputs'
    difference is small, the latch grows it in proportion to where it
    started, which is the input difference less the offset; so at one time
    after each start, the differences are in proportion to the inputs less
    the offset, and a line through them (a least-squares fit) crosses zero
    at the offset. The time is the earliest at which a cycle's difference
    reaches `level` in magnitude, within `window` after its start, so that
    none is read beyond it: early in the regeneration, but well above what
    the simulator's tolerances leave. Raises ValueError if no cycle's
    difference reaches `level`, or if the zero isn't between the smallest
    and the largest input, where the line would be extrapolated from a
    latch that may already be beyond its linear start.
    """
    ts = np.asarray(t, dtype=float)
    ys = np.real(np.asarray(outputs)).astype(float)
    if len(starts) != len(inputs) or len(inputs) < 2:
        raise ValueError(
            f"{len(starts)} starts and {len(inputs)} inputs: a line needs two "
            "cycles or more, each with its input"
        )
    delays = []
    for start in starts:
        inside = (ts >= start) & (ts <= start + window)
        found = crossings(ts[inside], np.abs(ys[inside]), level, "rising")
        if found:
            delays.append(found[0] - start)
    if not delays:
        raise ValueError(
            f"no cycle's outputs differ by {level:g} within {window:g} of its start"
        )
    delay = min(delays)
    values = [value_at(ts, ys, start + delay) for start in starts]
    slope, intercept = np.polyfit(np.asarray(inputs, dtype=float), values, 1)
    if slope == 0:
        raise ValueError("the outputs' difference doesn't change with the input")
    offset = float(-intercept / slope)
    if not min(inputs) <= offset <= max(inputs):
        raise ValueError(
            f"the offset, {offset:.4g} V, is outside the inputs "
            f"[{min(inputs):.4g}, {max(inputs):.4g}] V that it is found from"
        )
    return offset


def cutoff_frequency(
    frequency: ArrayLike, response: ArrayLike, drop_db: float = 3.0
) -> float:
    """The first frequency where the response has dropped `drop_db` below its
    value at the lowest frequency, interpolated in log frequency."""
    f = np.asarray(frequency, dtype=float)
    magnitude_db = db(response)
    target = magnitude_db[0] - drop_db
    log_f = np.log10(f)
    return 10 ** crossing(log_f, magnitude_db, target, "falling")


def settling_time(
    t: ArrayLike, y: ArrayLike, final: float, tolerance: float, start: float = 0.0
) -> float:
    """The time after `start` from which y stays within `tolerance` of `final`.

    Returns `start` if y is always within tolerance, and infinity if it never
    settles.
    """
    ts = np.asarray(t, dtype=float)
    ys = np.real(np.asarray(y))
    mask = ts >= start
    ts, ys = ts[mask], ys[mask]
    outside = np.nonzero(np.abs(ys - final) > tolerance)[0]
    if len(outside) == 0:
        return start
    last = outside[-1]
    if last == len(ts) - 1:
        return math.inf
    return float(ts[last + 1])
