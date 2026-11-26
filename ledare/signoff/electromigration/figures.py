"""The figures of a wire's or a cut's current that the check holds to the
PDK's limits (`FIGURES`), and their limits on a layer (`figure_limits`):
over an activity's period, each exact for a current linear between the
transient's times (`over_period`), and over the periods of an activity
at every condition together (`over_periods`); and what a net carries over
a period (`period_carried`).

A DC state's current is held by its size to the unidirectional limit.
An activity's time average is held to that limit too; where the PDK gives
a bidirectional limit (GF180MCU), the average over the direction with the
higher peak is held to it. Otherwise each direction's average is held to
the unidirectional limit (SKY130). The RMS current is held to the RMS
limit where the PDK gives one (SKY130's metals). `figure_limits` reads
which figures the descriptor gives, so the calculation follows those
figures rather than selecting a rule by PDK name."""

from __future__ import annotations

import math
from collections.abc import Sequence
from fractions import Fraction

import numpy as np
import numpy.typing as npt

from ledare.layout.tech import Tech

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
    average; and its RMS: each exact for a current linear between times
    (`over_periods`, of one period)."""
    return over_periods(response, [(w, times)])[0]


# How many of the values of a block of rows' currents over a period
# `over_periods` takes at a time: a megabyte of them, so that each block's
# temporaries stay in the processor's caches rather than each being a fresh
# allocation as large as every row's currents.
_BLOCK = 1 << 17


def over_periods(
    response: npt.NDArray[np.float64],
    periods: Sequence[tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]],
) -> list[npt.NDArray[np.float64]]:
    """The `FIGURES` of the current through each cross-section or cut over
    each of `periods`, what enters the regions at each time and the times
    (`w`, `times`), as `over_period` gives them, an array each in the given
    order. Exactly equal periods are integrated once, and regions with
    exactly equal currents at every period share a column of `response`
    in the RMS integral. Peak comparisons use the original columns: their
    regrouping can change which of two nearly equal peaks is larger.
    The original regions still determine what the net carries and whether
    its currents balance; only this integration combines them."""
    if not periods:
        return []
    rows = len(response)
    if not rows:
        return [np.zeros((0, len(FIGURES))) for _ in periods]

    distinct, inverse = _distinct_periods(periods)
    rms_response, rms_periods = _combined_regions(response, distinct)
    found = _integrated(response, distinct, rms_response, rms_periods)
    if len(distinct) == len(periods):
        return found
    # As before deduplication, each period owns its array: changing one
    # result must not change a duplicate period's result too.
    return [found[k].copy() for k in inverse]


def _distinct_periods(
    periods: Sequence[tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]],
) -> tuple[list[tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]], list[int]]:
    """The first of each exactly equal pair of currents and time samples,
    in their order, and the index of each original period's first."""
    first: dict[tuple[tuple[int, ...], bytes, bytes], int] = {}
    distinct = []
    inverse = []
    for w, times in periods:
        key = (w.shape, w.tobytes(), times.tobytes())
        if key not in first:
            first[key] = len(distinct)
            distinct.append((w, times))
        inverse.append(first[key])
    return distinct, inverse


def _combined_regions(
    response: npt.NDArray[np.float64],
    periods: Sequence[tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]],
) -> tuple[
    npt.NDArray[np.float64],
    list[tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]],
]:
    """Combine response columns whose regions have exactly equal currents
    at every period: their common waveform multiplies the sum of their
    response coefficients, by linearity, with no waveform approximated.
    This reduces the RMS quadratic form only: the original columns still
    determine the sampled currents and which direction has the higher peak."""
    groups: dict[tuple[bytes, ...], list[int]] = {}
    for k in range(response.shape[1]):
        key = tuple(w[k].tobytes() for w, _ in periods)
        groups.setdefault(key, []).append(k)
    if len(groups) == response.shape[1]:
        return response, list(periods)
    columns = list(groups.values())
    combined = np.stack([response[:, group].sum(axis=1) for group in columns], axis=1)
    representatives = [group[0] for group in columns]
    return combined, [(w[representatives], times) for w, times in periods]


def _integrated(
    response: npt.NDArray[np.float64],
    periods: Sequence[tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]],
    rms_response: npt.NDArray[np.float64],
    rms_periods: Sequence[tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]],
) -> list[npt.NDArray[np.float64]]:
    """Integrate distinct periods: time averages in one product, then
    sizes, peaks and squares a period and a block of rows at a time.
    Only the RMS quadratic form uses the combined response columns;
    comparing peaks after regrouping can choose the other direction,
    whose time average may be much smaller, hiding an over-limit wire."""
    rows = len(response)
    durations = np.array([times[-1] - times[0] for _, times in periods])
    averages = (
        np.stack([w @ _trapezoid(times) for w, times in periods], axis=1) / durations
    )
    mean = response @ averages
    found = []
    for k, (w, times) in enumerate(periods):
        weights = _trapezoid(times)
        steps = np.diff(times)
        gram = _gram(rms_periods[k][0], steps)
        size = np.empty(rows)
        squares = np.empty(rows)
        higher = np.empty(rows, dtype=bool)
        block = max(1, _BLOCK // len(times))
        for first in range(0, rows, block):
            part = response[first : first + block]
            here = slice(first, first + len(part))
            current = part @ w
            size[here] = np.abs(current) @ weights + _crossings(current, steps)
            higher[here] = _higher(part, w, current)
            rms_part = rms_response[here]
            squares[here] = ((rms_part @ gram) * rms_part).sum(axis=1)
        size /= durations[k]
        squares /= durations[k]
        up = np.maximum((size + mean[:, k]) / 2, 0)
        down = np.maximum((size - mean[:, k]) / 2, 0)
        found.append(
            np.stack(
                [
                    np.abs(mean[:, k]),
                    np.where(higher, up, down),
                    np.maximum(up, down),
                    np.sqrt(np.maximum(squares, 0)),
                ],
                axis=1,
            )
        )
    return found


def _higher(
    part: npt.NDArray[np.float64],
    w: npt.NDArray[np.float64],
    current: npt.NDArray[np.float64],
) -> npt.NDArray[np.bool_]:
    """Whether each row's current, `part @ w`, computed as `current`, peaks
    at least as high one way as the other, as exact arithmetic decides it.
    A BLAS rounds the product as it will, in its own order, and with fused
    multiply-adds or not, so that two peaks within its rounding compare
    otherwise on another machine (macOS's Accelerate and OpenBLAS differ).
    Each value of the product is within a dot product's error bound of the
    exact one, `_ROUNDING` times the sum of its terms' sizes. A row's peaks
    apart by more than their bounds compare as computed. A cheap bound, of
    every term at the period's largest entering current, clears most rows
    at once; each row that it doesn't is held to its terms' own bound at
    each time, which is 0 where no term is, and compared exactly only where
    that leaves the answer open (`_exactly_higher`)."""
    top = current.max(axis=1)
    bottom = current.min(axis=1)
    higher = top >= -bottom
    rounding = _ROUNDING * (w.shape[0] + 1)
    loose = rounding * np.abs(part).sum(axis=1) * (np.abs(w).max() if w.size else 0.0)
    near = np.isfinite(top) & np.isfinite(bottom) & np.isfinite(loose)
    near &= np.abs(top + bottom) <= 2 * loose
    rows = np.flatnonzero(near)
    if not rows.size:
        return higher
    values = current[rows]
    error = rounding * (np.abs(part[rows]) @ np.abs(w))
    least_most = (values - error).max(axis=1)
    most_least = (values + error).min(axis=1)
    lowest = least_most + (values - error).min(axis=1)
    highest = (values + error).max(axis=1) + most_least
    for i, row in enumerate(rows):
        if lowest[i] > 0 or highest[i] < 0:
            higher[row] = lowest[i] > 0
        elif error[i].any():
            higher[row] = _exactly_higher(
                part[row], w, values[i], error[i], least_most[i], most_least[i]
            )
    return higher


# Twice a dot product's relative error bound per term, the unit roundoff:
# the bound of `_higher`, times the number of terms and one, with room for
# the rounding of the bound's own sum and of its subtraction from a value.
_ROUNDING = 2 * float(np.finfo(np.float64).eps)


def _exactly_higher(
    coefficients: npt.NDArray[np.float64],
    w: npt.NDArray[np.float64],
    current: npt.NDArray[np.float64],
    error: npt.NDArray[np.float64],
    least_most: float,
    most_least: float,
) -> bool:
    """Whether the exact current `coefficients @ w` peaks at least as high
    one way as the other, from its values at the times where it can peak:
    where its computed `current`, within `error` of the exact value at each
    time, can be above `least_most`, the least its most can be, or below
    `most_least`, the most its least can be. A value of no error is exact,
    as each of its terms is 0, and those are compared as they are; any
    other is summed exactly, first rounded once (`_rounded`): exact values
    compare as their roundings do but where those are equal and not 0, and
    then as their `Fraction`s do, at the times so rounded."""
    most_times = np.flatnonzero(current + error >= least_most)
    least_times = np.flatnonzero(current - error <= most_least)
    rounded = _rounded(coefficients, w, np.union1d(most_times, least_times))
    if rounded is None:
        most = _exact(coefficients, w, current, error, most_times, largest=True)
        least = _exact(coefficients, w, current, error, least_times, largest=False)
        return most >= -least
    exactly = np.where(error == 0, current, rounded)
    top, bottom = exactly[most_times].max(), exactly[least_times].min()
    # A rounding of an exact sum of doubles is 0 only where the sum is, as a
    # sum of doubles is a whole number of the least subnormal.
    if top != -bottom or top == 0:
        return bool(top >= -bottom)
    most = _exact(
        coefficients,
        w,
        current,
        error,
        most_times[exactly[most_times] == top],
        largest=True,
    )
    least = _exact(
        coefficients,
        w,
        current,
        error,
        least_times[exactly[least_times] == bottom],
        largest=False,
    )
    return most >= -least


def _exact(
    coefficients: npt.NDArray[np.float64],
    w: npt.NDArray[np.float64],
    current: npt.NDArray[np.float64],
    error: npt.NDArray[np.float64],
    times: npt.NDArray[np.intp],
    largest: bool,
) -> Fraction:
    """The most, or the least, of the exact current at `times`: a value of
    no error as it is, any other summed as `Fraction`s."""
    known = current[times[error[times] == 0]]
    values = [
        sum(
            (Fraction(a) * Fraction(b) for a, b in zip(coefficients, w[:, t])),
            Fraction(0),
        )
        for t in times[error[times] != 0]
    ]
    if known.size:
        values.append(Fraction(float(known.max() if largest else known.min())))
    return max(values) if largest else min(values)


# Veltkamp's splitter for doubles, 2^27 + 1, which splits a double into two
# halves whose products are exact; and the bounds within which Dekker's
# product's error is a double, of the products and of the factors.
_SPLITTER = 134217729.0
_LEAST = 2.0**-960
_MOST = 2.0**995


def _rounded(
    coefficients: npt.NDArray[np.float64],
    w: npt.NDArray[np.float64],
    times: npt.NDArray[np.intp],
) -> npt.NDArray[np.float64] | None:
    """The exact current `coefficients @ w` at each of `times`, rounded once
    to the nearest double (an array of every time, NaN at the others): each
    product's exact value a double and its error (Dekker's product), whose
    sum `math.fsum` rounds correctly. None where a product or a factor is
    beyond the bounds of that exactness (`_LEAST`, `_MOST`)."""
    found = np.full(w.shape[1], np.nan)
    terms = np.flatnonzero(coefficients)
    if not times.size or not terms.size:
        found[times] = 0.0
        return found
    a = coefficients[terms][:, None]
    b = w[terms][:, times]
    product = a * b
    nonzero = product != 0
    if (
        (np.abs(product[nonzero]) < _LEAST).any()
        or (np.abs(a) > _MOST).any()
        or (np.abs(b) > _MOST).any()
        or ((b != 0) & ~nonzero).any()
    ):
        return None

    def split(
        x: npt.NDArray[np.float64],
    ) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]:
        scaled = _SPLITTER * x
        high = scaled - (scaled - x)
        return high, x - high

    (ah, al), (bh, bl) = split(a), split(b)
    lost = al * bl - (((product - ah * bh) - al * bh) - ah * bl)
    for column, t in enumerate(times):
        found[t] = math.fsum([*product[:, column], *lost[:, column]])
    return found


def _gram(
    w: npt.NDArray[np.float64], steps: npt.NDArray[np.float64]
) -> npt.NDArray[np.float64]:
    """The integral over a period of the square of a current linear between
    its times, `steps` apart, as a quadratic form of what enters the
    regions, `w`."""
    early, late = w[:, :-1] * steps, w[:, 1:]
    gram: npt.NDArray[np.float64] = (
        early @ w[:, :-1].T
        + (w[:, 1:] * steps) @ late.T
        + (early @ late.T + (early @ late.T).T) / 2
    ) / 3
    return gram


def _crossings(
    current: npt.NDArray[np.float64], steps: npt.NDArray[np.float64]
) -> npt.NDArray[np.float64]:
    """What the trapezoid rule overstates of each row's size, where its
    current changes sign within a step, as a negative number: |a| and |b|
    a step apart, of opposite signs, have (a^2 + b^2) / (2 (|a| + |b|)) of
    the step, (|a| + |b|) / 2 less |a| |b| / (|a| + |b|); computed over
    every step at once, as many change sign."""
    a, b = current[:, :-1], current[:, 1:]
    across = np.maximum(-(a * b), 0.0)
    ends = np.abs(a) + np.abs(b)
    over = np.divide(across, ends, out=np.zeros_like(across), where=across > 0)
    found: npt.NDArray[np.float64] = -(over @ steps)
    return found
