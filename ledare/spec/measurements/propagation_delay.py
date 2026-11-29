# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""PropagationDelay: a logic gate's delays, from each edge of its input to
the output's edge that it drives, in a transient.

Its fixture drives the input through a rising and a falling edge, as a
pulse does; the type plans the transient that its parameters state, so
that an instance beside another of the same transient, as an
EnergyPerCycle of the same cycle, shares its simulation. Each edge is
timed where it first crosses `level`, half the supply, interpolated
linearly between the transient's points either side. The output's rising
edge follows the input's falling one for an inverting gate, and its rising
one for a non-inverting gate; and its falling edge the other. It shows
both transitions cropped around their crossings, the input's crossing at
0 s and the output's at the delay (`PropagationDelay.show`).
"""

from __future__ import annotations

import math

import numpy as np
import numpy.typing as npt

from ledare import analysis
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Tran
from ledare.spec.conditions import Condition
from ledare.spec.measurements import figure as shown
from ledare.spec.measurements import program
from ledare.spec.measurements.measurement_type import Fixture, Results, Simulation
from ledare.spec.measurements.propagation_delay_pb2 import (
    PropagationDelayParameters,
    PropagationDelayResult,
)

# Fractions of a waveform's swing from its starting rail at which an edge
# starts (before its crossing) and ends (after it), and the share of the
# combined edge span added on each side of the cropped window.
_EDGE_START = 0.1
_EDGE_END = 0.9
_WINDOW_PAD = 0.35
# The quantile of `_rails` on the low side of the level; its complement is
# the high side's.
_RAIL_TAIL = 0.1


def _edges(
    parameters: PropagationDelayParameters, fixture: Fixture, results: Results
) -> tuple[
    npt.NDArray[np.float64],
    npt.NDArray[np.float64],
    npt.NDArray[np.float64],
    float,
    float,
    float,
    float,
]:
    """The transient's time, input and output voltages, and the four
    crossings of `level` (input rise, input fall, output rise, output
    fall), in seconds and volts."""
    (transient,) = results.sessions[0]
    t = transient.x
    level = value_in(parameters.level, "V")
    vin = np.real(transient.v(fixture.net(parameters.input)))
    vout = np.real(transient.v(fixture.net(parameters.output)))
    input_rise = analysis.crossing(t, vin, level, "rising")
    input_fall = analysis.crossing(t, vin, level, "falling")
    output_rise = analysis.crossing(t, vout, level, "rising")
    output_fall = analysis.crossing(t, vout, level, "falling")
    return t, vin, vout, input_rise, input_fall, output_rise, output_fall


def _rails(
    t: npt.NDArray[np.float64], y: npt.NDArray[np.float64], level: float
) -> tuple[float, float]:
    """The low and the high rail of `y` about `level`, for the figure's
    crop: weighted quantiles, in ascending order, of its finite samples
    below `level` (the `_RAIL_TAIL` quantile) and of those above (the
    1 - `_RAIL_TAIL` quantile), by the weights that the code below gives;
    where a side's samples have no weight in all, the one of them farthest
    from `level`. NaN where `y` has no finite sample on a side."""
    weight = np.abs(np.gradient(t)) if len(t) > 1 else np.ones_like(t)

    def rail(side: npt.NDArray[np.bool_], tail: float) -> float:
        values, weights = y[side], weight[side]
        if len(values) == 0:
            return math.nan
        order = np.argsort(values, kind="stable")
        spent = np.cumsum(weights[order])
        if not spent[-1] > 0.0:
            return float(values[order][-1 if tail > 0.5 else 0])
        at = int(np.searchsorted(spent, tail * spent[-1], side="left"))
        return float(values[order][min(at, len(values) - 1)])

    finite = np.isfinite(y)
    return (
        rail(finite & (y < level), _RAIL_TAIL),
        rail(finite & (y > level), 1.0 - _RAIL_TAIL),
    )


def _edge_bounds(
    t: npt.NDArray[np.float64],
    y: npt.NDArray[np.float64],
    crossing: float,
    rising: bool,
    level: float,
) -> tuple[float, float]:
    """Where `y` first lies within `_EDGE_START` of its starting rail before
    `crossing` and where it first reaches `_EDGE_END` of the way to its target
    rail after `crossing`, its rails `_rails`'."""
    lo, hi = _rails(t, y, level)
    swing = hi - lo
    if not (math.isfinite(swing) and swing > 0.0):
        return crossing, crossing

    # Orient `s` so the edge rises across `lvl` from `start_rail` by `swing`.
    s = y if rising else -y
    lvl = level if rising else -level
    start_rail = lo if rising else -hi

    def walk(
        ts: npt.NDArray[np.float64],
        vs: npt.NDArray[np.float64],
        sign: float,
        target: float,
    ) -> float:
        origin = sign * lvl
        last_t = crossing
        best_t = crossing
        best_v = origin
        for ti, vi in zip(ts, vs, strict=True):
            ti_f = float(ti)
            vi_f = float(vi)
            if not math.isfinite(vi_f):
                return last_t
            v = sign * vi_f
            if v < origin or (best_v > origin and v <= origin):
                return best_t
            last_t = ti_f
            if v > best_v:
                best_v = v
                best_t = ti_f
            if v >= target:
                return ti_f
        return last_t

    before = t < crossing
    start = walk(
        t[before][::-1],
        s[before][::-1],
        -1.0,
        -(start_rail + _EDGE_START * swing),
    )
    after = t > crossing
    end = walk(
        t[after],
        s[after],
        1.0,
        start_rail + _EDGE_END * swing,
    )
    return start, end


def _window(
    t: npt.NDArray[np.float64],
    vin: npt.NDArray[np.float64],
    vout: npt.NDArray[np.float64],
    t_in: float,
    t_out: float,
    in_rising: bool,
    out_rising: bool,
    level: float,
) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.float64], npt.NDArray[np.float64]]:
    """The time relative to `t_in`, and the input and output voltages,
    cropped around the transition `(t_in, t_out)` so each waveform's edge is
    shown whole."""
    in_start, in_end = _edge_bounds(t, vin, t_in, in_rising, level)
    out_start, out_end = _edge_bounds(t, vout, t_out, out_rising, level)
    edge_start = min(in_start, out_start, t_in, t_out)
    edge_end = max(in_end, out_end, t_in, t_out)
    span = edge_end - edge_start
    if not (math.isfinite(span) and span > 0.0):
        return t - t_in, vin, vout
    pad = _WINDOW_PAD * span
    win_lo = max(float(t[0]), edge_start - pad)
    win_hi = min(float(t[-1]), edge_end + pad)
    if win_lo >= win_hi:
        return t - t_in, vin, vout
    inside = (t > win_lo) & (t < win_hi)
    ts = np.concatenate([[win_lo], t[inside], [win_hi]])
    vin_c = np.concatenate(
        [[np.interp(win_lo, t, vin)], vin[inside], [np.interp(win_hi, t, vin)]]
    )
    vout_c = np.concatenate(
        [[np.interp(win_lo, t, vout)], vout[inside], [np.interp(win_hi, t, vout)]]
    )
    return ts - t_in, vin_c, vout_c


class PropagationDelay:
    """A logic gate's delays, from its input's edges to its output's, each
    timed at a level, half the supply."""

    parameters = PropagationDelayParameters
    result = PropagationDelayResult

    def plan(
        self,
        parameters: PropagationDelayParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        """The transient that `parameters` state, of `fixture`, whose roles
        it checks; raises ValueError for a transient that can't run."""
        fixture.net(parameters.input)
        fixture.net(parameters.output)
        step = value_in(parameters.step, "s")
        stop = value_in(parameters.stop, "s")
        max_step = value_in(parameters.max_step, "s")
        if not (0 < step and 0 < stop and 0 < max_step):
            raise ValueError(
                f"a transient of steps of {step:g} s, at most {max_step:g} s, "
                f"to {stop:g} s"
            )
        return Simulation(analyses=(Tran(step, stop, max_step_s=max_step),))

    def extract(
        self,
        parameters: PropagationDelayParameters,
        fixture: Fixture,
        results: Results,
    ) -> PropagationDelayResult:
        _, _, _, input_rise, input_fall, output_rise, output_fall = _edges(
            parameters, fixture, results
        )
        # The input's edges that drive the output's rise and its fall.
        drives_rise, drives_fall = (
            (input_fall, input_rise)
            if parameters.inverting
            else (input_rise, input_fall)
        )
        return PropagationDelayResult(
            rising=Quantity(value=output_rise - drives_rise, unit="s"),
            falling=Quantity(value=output_fall - drives_fall, unit="s"),
        )

    def show(
        self,
        parameters: PropagationDelayParameters,
        fixture: Fixture,
        results: Results,
        result: PropagationDelayResult,
    ) -> shown.Figure:
        """Both output edges, rising on top and falling below, each cropped
        around its transition with time measured from the driving input
        crossing of `level`."""
        t, vin, vout, input_rise, input_fall, output_rise, output_fall = _edges(
            parameters, fixture, results
        )
        level = value_in(parameters.level, "V")
        inverting = parameters.inverting
        drives_rise, drives_fall = (
            (input_fall, input_rise) if inverting else (input_rise, input_fall)
        )
        rise_drive_label, fall_drive_label = (
            ("input fall", "input rise") if inverting else ("input rise", "input fall")
        )
        rising = value_in(result.rising, "s")
        falling = value_in(result.falling, "s")
        edges = (
            (
                "rising",
                drives_rise,
                output_rise,
                not inverting,
                True,
                rising,
                rise_drive_label,
                "output rising",
            ),
            (
                "falling",
                drives_fall,
                output_fall,
                inverting,
                False,
                falling,
                fall_drive_label,
                "output falling",
            ),
        )
        panels: list[shown.Panel] = []
        for (
            field,
            t_in,
            t_out,
            in_rising,
            out_rising,
            delay,
            drive_label,
            out_label,
        ) in edges:
            dt, vin_c, vout_c = _window(
                t, vin, vout, t_in, t_out, in_rising, out_rising, level
            )
            panels.append(
                shown.panel(
                    shown.axis(f"time from {drive_label}", "s"),
                    shown.axis(f"voltage, {out_label}", "V"),
                    [
                        shown.curve("output", dt, vout_c),
                        shown.curve("input", dt, vin_c),
                    ],
                    markers=[
                        shown.marker(0.0, level, "input"),
                        shown.marker(delay, level, field, field),
                    ],
                    references=[shown.reference("y", level, "level")],
                )
            )
        caption = (
            "rising is the time from the input's falling crossing of the timing "
            "level to the output's rising crossing, and falling from its rising "
            "crossing to the output's falling crossing."
            if inverting
            else "rising is the time from the input's rising crossing of the "
            "timing level to the output's rising crossing, and falling from its "
            "falling crossing to the output's falling crossing."
        )
        return shown.figure(
            panels,
            caption,
            [shown.place("rising", 0, "x"), shown.place("falling", 1, "x")],
        )


if __name__ == "__main__":
    program.serve(PropagationDelay())
