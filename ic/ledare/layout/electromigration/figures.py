"""The figures of a wire's or a cut's current that the check holds to the
PDK's limits (`FIGURES`), and their limits on a layer (`figure_limits`):
over an activity's period, each exact for a current linear between the
transient's times (`over_period`); and what a net carries over a period
(`period_carried`)."""

from __future__ import annotations

import math

import numpy as np
import numpy.typing as npt

from ic.ledare.layout.tech import Tech

# The figures of a wire's current that the check holds to the PDK's limits
# (`WireCurrent.figure` in electromigration_report.proto), in the order in which it
# names the first of those as near their limits: a DC state's current, or
# an activity's time average, to the unidirectional limit; over an
# activity's period, the average over the direction with the higher peak
# to the bidirectional limit, where the PDK gives one, as GF180MCU's design
# manual holds a current that reverses (14.2), else each direction's
# average to the unidirectional limit, the conservative bound where it
# gives none, as SKY130's tech LEF doesn't; and the RMS current to the RMS
# limit, where it gives one (decisions/verification.md, "A current that
# reverses is held ...").
FIGURES = ("average", "bidirectional", "each direction", "rms")


def figure_limits(
    tech: Tech, temperature_c: float, layer: str, below: str
) -> tuple[float, float, float, float]:
    """The limits of `FIGURES` of a wire or cut on `layer`, on `below` for
    a contact, at a junction of `temperature_c`, in mA per um or per cut:
    NaN for one that doesn't apply, 0 for a layer that no source limits,
    whose average and each direction's are reported by their values."""
    if layer in tech.unlimited:
        return (0.0, math.nan, 0.0, math.nan)
    below = below if tech.is_cut(layer) else ""
    steady = tech.current_limit(layer, temperature_c, below)
    reversing = (
        tech.reversing_limit(layer, temperature_c, "bidirectional", below)
        if tech.gives(layer, temperature_c, "bidirectional", below)
        else math.nan
    )
    rms = (
        tech.reversing_limit(layer, temperature_c, "rms", below)
        if tech.gives(layer, temperature_c, "rms", below)
        else math.nan
    )
    return (steady, reversing, steady if math.isnan(reversing) else math.nan, rms)


def period_carried(
    times: npt.NDArray[np.float64], w: npt.NDArray[np.float64]
) -> tuple[float, float]:
    """What a net carries over an activity's period, of what enters its
    regions at each of `times` (`w`, a row each): its average over the
    period of the larger of what enters and what leaves, and its most."""
    if not len(w):
        return 0.0, 0.0
    each = np.maximum(
        np.where(w > 0, w, 0).sum(axis=0), -np.where(w < 0, w, 0).sum(axis=0)
    )
    weights = _trapezoid(times)
    return float(each @ weights / (times[-1] - times[0])), float(each.max())


def _trapezoid(times: npt.NDArray[np.float64]) -> npt.NDArray[np.float64]:
    """The weight of each of `times` in the integral, by the trapezoid rule,
    of a function linear between them."""
    steps = np.diff(times)
    weights = np.zeros(len(times))
    weights[:-1] += steps / 2
    weights[1:] += steps / 2
    return weights


def over_period(
    response: npt.NDArray[np.float64],
    w: npt.NDArray[np.float64],
    times: npt.NDArray[np.float64],
) -> npt.NDArray[np.float64]:
    """The `FIGURES` of the current through each cross-section or cut, over
    an activity's period, a row each: `response`, its current in its unit
    for an ampere into each of the net's regions here, a column each, and
    `w`, what enters each of those regions, a row each, at each of
    `times`, linear between them. Its time average's size; its average
    over the direction with the higher peak; its larger direction's
    average; and its RMS: each exact for a current linear between times."""
    rows = len(response)
    if not rows:
        return np.zeros((0, len(FIGURES)))
    period = times[-1] - times[0]
    steps = np.diff(times)
    weights = _trapezoid(times)
    mean = response @ (w @ weights) / period
    # The integral of the square of a current linear between times, as a
    # quadratic form of what enters the regions.
    early, late = w[:, :-1] * steps, w[:, 1:]
    gram = (
        early @ w[:, :-1].T
        + (w[:, 1:] * steps) @ late.T
        + (early @ late.T + (early @ late.T).T) / 2
    ) / 3
    squares = np.einsum("ij,jk,ik->i", response, gram, response) / period
    current = response @ w
    size = np.abs(current) @ weights
    # Where the current changes sign within a step, the trapezoid's size
    # overstates its integral: |a| and |b| a step apart, of opposite signs,
    # have (a^2 + b^2) / (2 (|a| + |b|)) of it.
    a, b = current[:, :-1], current[:, 1:]
    i, j = np.nonzero(a * b < 0)
    if len(i):
        ends = np.abs(a[i, j]) + np.abs(b[i, j])
        exact = (a[i, j] ** 2 + b[i, j] ** 2) / (2 * ends) * steps[j]
        np.add.at(size, i, exact - ends / 2 * steps[j])
    size /= period
    up = np.maximum((size + mean) / 2, 0)
    down = np.maximum((size - mean) / 2, 0)
    higher = current.max(axis=1) >= -current.min(axis=1)
    return np.stack(
        [
            np.abs(mean),
            np.where(higher, up, down),
            np.maximum(up, down),
            np.sqrt(np.maximum(squares, 0)),
        ],
        axis=1,
    )
