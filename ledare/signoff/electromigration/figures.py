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
            higher[here] = current.max(axis=1) >= -current.min(axis=1)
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
