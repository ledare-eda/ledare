"""Measurements on simulation results, for benches."""

from __future__ import annotations

import math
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


def integral(x: ArrayLike, y: ArrayLike, start: float, stop: float) -> float:
    """The integral of y over x from `start` to `stop`, by the trapezoidal
    rule, with y interpolated linearly at the ends: a supply's charge from
    its current over a cycle of a transient, say. x must be increasing."""
    xs = np.asarray(x, dtype=float)
    ys = np.real(np.asarray(y)).astype(float)
    inside = (xs > start) & (xs < stop)
    points = np.concatenate([[start], xs[inside], [stop]])
    values = np.concatenate(
        [[np.interp(start, xs, ys)], ys[inside], [np.interp(stop, xs, ys)]]
    )
    return float(np.sum(np.diff(points) * (values[1:] + values[:-1]) / 2))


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
