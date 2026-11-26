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
from ledare.signoff.electromigration import _network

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
    period of the larger of what enters and what leaves, and its most. The
    crate `em_network` finds it (figures.rs)."""
    if not len(w):
        return 0.0, 0.0
    return _network.period_carried(_vector(times), _matrix(w))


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


def over_periods(
    response: npt.NDArray[np.float64],
    periods: Sequence[tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]],
) -> list[npt.NDArray[np.float64]]:
    """The `FIGURES` of the current through each cross-section or cut over
    each of `periods`, what enters the regions at each time and the times
    (`w`, `times`), as `over_period` gives them, an array each in the given
    order. The crate `em_network` finds them (figures.rs): exactly equal
    periods are integrated once, and regions with exactly equal currents at
    every period share a column of `response` in the RMS integral only;
    which way a current peaks higher is exact arithmetic's answer, whatever
    its products round to. Its products and sums are the crate's, in its
    order, as NumPy's BLAS's were in its: each figure is within Decided 8's
    tolerance of what NumPy gave (decisions/verification.md, "The tolerance
    that a port starts from")."""
    if not periods:
        return []
    rows = len(response)
    if not rows:
        # No cross-section or cut: each period's figures none, whatever
        # its currents and times, as base gave them.
        return [np.zeros((0, len(FIGURES))) for _ in periods]
    found = _network.over_periods(
        _matrix(response), [(_matrix(w), _vector(times)) for w, times in periods]
    )
    return [
        np.frombuffer(figures, dtype=np.float64).reshape(rows, len(FIGURES))
        for figures in found
    ]


def _matrix(array: npt.ArrayLike) -> npt.NDArray[np.float64]:
    """`array` as the crate reads a matrix: float64, a row after another."""
    return np.asarray(array, dtype=np.float64, order="C")


def _vector(array: npt.ArrayLike) -> npt.NDArray[np.float64]:
    """`array` as the crate reads a vector: float64, contiguous, of its own
    rank, which the crate refuses unless it is one."""
    return np.asarray(array, dtype=np.float64, order="C")
