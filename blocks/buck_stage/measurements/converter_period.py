# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""ConverterPeriod, the buck stage's own measurement type: a buck
converter's periodic state, its last period of a transient from both
switches off and the inductor without current, and what it does to the
stage. One user (proposals/done/measurements.md, "Custom types").

Its fixture is the converter around the stage, whose gates' sources drive
them apart with pulses of `period`, which its bench times, and whose
inductor a source of 0 V meters; the type plans `periods` periods and
reads the last: how far lx falls below ground and rises above the supply;
the energy that the period loses, what the supply and the gates' drivers
give the stage less what it passes on to the inductor, each by the
trapezoidal rule; and the inductor's average and least currents, and how
far its average moved from the period before's.

A gate's driver takes from the supply the charge that it drives into its
gate while it pulls the gate up, from the start of its rising edge to the
start of its falling one, at the supply's voltage; pulling it down, it
takes the charge to ground, which costs its supply nothing. The high side's
gate is up from its rise to the next period's fall, a window that wraps
around the period's start. It shows the transient's waveforms, each period's
negative least lx and last-period running energy loss (`ConverterPeriod.show`).
"""

from __future__ import annotations

import math
from dataclasses import dataclass

import numpy as np
import numpy.typing as npt

from blocks.buck_stage.measurements.converter_period_pb2 import (
    ConverterPeriodParameters,
    ConverterPeriodResult,
)
from ledare import analysis
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Result, Tran
from ledare.spec.conditions import Condition
from ledare.spec.measurements import figure as shown
from ledare.spec.measurements import program, roles_pb2
from ledare.spec.measurements.measurement_type import Fixture, Results, Simulation


@dataclass(frozen=True)
class _Reading:
    """Waveforms and parameters read from a converter transient, shared by
    `extract` and `show`."""

    result: Result
    lx_net: str
    supply: float
    period: float
    start: float
    stop: float
    high_falls: float
    high_rises: float
    low_rises: float
    low_falls: float
    x: npt.NDArray[np.float64]
    last: npt.NDArray[np.bool_]
    lx: npt.NDArray[np.float64]
    supplied: npt.NDArray[np.float64]
    inductor: npt.NDArray[np.float64]
    high: npt.NDArray[np.float64]
    low: npt.NDArray[np.float64]


def _windows(
    parameters: ConverterPeriodParameters,
) -> tuple[float, float, float, float]:
    """The gates' edges in a period, from its start: the high side's fall
    and rise and the low side's rise and fall, in seconds."""
    return (
        value_in(parameters.high_gate_falls, "s"),
        value_in(parameters.high_gate_rises, "s"),
        value_in(parameters.low_gate_rises, "s"),
        value_in(parameters.low_gate_falls, "s"),
    )


def _read(
    parameters: ConverterPeriodParameters,
    fixture: Fixture,
    results: Results,
) -> _Reading:
    """Reads the transient's waveforms and windows, shared by `extract` and
    `show`."""
    (result,) = results.sessions[0]
    supply = value_in(parameters.supply_voltage, "V")
    period = value_in(parameters.period, "s")
    start = (parameters.periods - 1) * period
    stop = parameters.periods * period
    x = np.asarray(result.x)
    last = (x >= start) & (x <= stop)
    lx_net = fixture.net(parameters.lx)
    lx = np.real(result.v(lx_net))
    # ngspice's current of a source flows from p through it to n: what
    # the supply drives into the stage, and the gates' drivers into the
    # gates, are their negatives; the meter's is what lx gives the
    # inductor.
    supplied = -np.real(result.i(fixture.source(parameters.supply).name))
    inductor = np.real(result.i(fixture.source(parameters.meter).name))
    high_falls, high_rises, low_rises, low_falls = _windows(parameters)
    high = -np.real(result.i(fixture.source(parameters.high_gate).name))
    low = -np.real(result.i(fixture.source(parameters.low_gate).name))
    return _Reading(
        result=result,
        lx_net=lx_net,
        supply=supply,
        period=period,
        start=start,
        stop=stop,
        high_falls=high_falls,
        high_rises=high_rises,
        low_rises=low_rises,
        low_falls=low_falls,
        x=x,
        last=last,
        lx=lx,
        supplied=supplied,
        inductor=inductor,
        high=high,
        low=low,
    )


def _grounds(fixture: Fixture) -> frozenset[str]:
    """The ground port names of `fixture`'s testbench module."""
    return frozenset(
        port.name
        for port in fixture.testbench.module.ports
        if port.role == circuit_pb2.Port.GROUND
    )


def _net_voltage(
    result: Result,
    net: str,
    grounds: frozenset[str],
    size: int,
) -> npt.NDArray[np.float64]:
    """The voltage of testbench net `net` in `result`, zero for ground."""
    if net in grounds:
        return np.zeros(size, dtype=float)
    return np.real(result.v(net)).astype(float)


def _source_voltage(
    result: Result,
    fixture: Fixture,
    role: roles_pb2.Source,
    grounds: frozenset[str],
    size: int,
) -> tuple[str, npt.NDArray[np.float64]] | None:
    """The label and voltage across `role` (`v(p) - v(n)`), or None when a
    non-ground terminal net was not saved by the transient."""
    source = fixture.source(role).voltage_source
    try:
        vp = _net_voltage(result, source.p, grounds, size)
        vn = _net_voltage(result, source.n, grounds, size)
    except KeyError:
        return None
    label = source.p if source.n in grounds else role.name
    return label, vp - vn


def _running_window(
    x: npt.NDArray[np.float64],
    y: npt.NDArray[np.float64],
    start: float,
    stop: float,
    grid: npt.NDArray[np.float64],
) -> npt.NDArray[np.float64]:
    """Running trapezoidal integral of `(x, y)` over `[start, stop]` evaluated
    on `grid`, matching `analysis.integral` at `stop`."""
    out = np.zeros_like(grid, dtype=float)
    if stop <= start:
        return out
    mask = (grid >= start) & (grid <= stop)
    points = grid[mask]
    if len(points) < 2:
        return out
    values = np.interp(points, x, y)
    trapezoids = np.diff(points) * (values[1:] + values[:-1]) / 2
    cumulative = np.concatenate([[0.0], np.cumsum(trapezoids)])
    out[mask] = cumulative
    out[grid > stop] = cumulative[-1]
    return out


def _running_energy(
    read: _Reading,
) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]:
    """The last-period time grid and cumulative energy lost from `start` up to
    each point, by the same terms and trapezoidal rule as `extract`."""
    x = np.asarray(read.x, dtype=float)
    start, stop = read.start, read.stop

    def clamp(t: float) -> float:
        return min(max(t, start), stop)

    t_hf = clamp(start + read.high_falls)
    t_hr = clamp(start + read.high_rises)
    t_lr = clamp(start + read.low_rises)
    t_lf = clamp(start + read.low_falls)
    inside = (x > start) & (x < stop)
    grid = np.unique(np.concatenate([[start, t_hf, t_hr, t_lr, t_lf, stop], x[inside]]))
    supplied = np.asarray(read.supplied, dtype=float)
    passed_on_power = np.asarray(read.lx * read.inductor, dtype=float)
    high = np.asarray(read.high, dtype=float)
    low = np.asarray(read.low, dtype=float)
    given = read.supply * _running_window(x, supplied, start, stop, grid)
    passed_on = _running_window(x, passed_on_power, start, stop, grid)
    drivers = read.supply * (
        _running_window(x, high, start, t_hf, grid)
        + _running_window(x, high, t_hr, stop, grid)
        + _running_window(x, low, t_lr, t_lf, grid)
    )
    return grid, given + drivers - passed_on


def _per_period_undershoot(
    read: _Reading,
    periods: int,
    last_time: float,
    last_undershoot: float,
) -> tuple[list[float], list[float]]:
    """The negative of each period's least lx (`-min(lx)`, negative where lx
    stays above vss) at the instant it occurs, ending at
    `(last_time, last_undershoot)` for the last period."""
    times: list[float] = []
    values: list[float] = []
    for k in range(periods - 1):
        p_start = k * read.period
        p_stop = (k + 1) * read.period
        mask = (read.x >= p_start) & (read.x <= p_stop)
        if not np.any(mask):
            continue
        x_p = read.x[mask]
        lx_p = read.lx[mask]
        idx = int(np.argmin(lx_p))
        times.append(float(x_p[idx]))
        values.append(-float(lx_p[idx]))
    times.append(last_time)
    values.append(last_undershoot)
    return times, values


# How long before the last period the figure opens, in periods, where the
# transient has that much before it.
_OPEN_LEAD = 0.1


class ConverterPeriod:
    """The last period of a buck converter's transient, and what it does to
    its stage."""

    parameters = ConverterPeriodParameters
    result = ConverterPeriodResult

    def plan(
        self,
        parameters: ConverterPeriodParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        """`periods` periods of the transient, of `fixture`, whose roles it
        checks; raises ValueError for a transient that can't run, fewer
        periods than a last and one before it, or gates' edges outside a
        period or out of their order."""
        for source in (
            parameters.supply,
            parameters.high_gate,
            parameters.low_gate,
            parameters.meter,
        ):
            fixture.source(source)
        fixture.net(parameters.lx)
        period = value_in(parameters.period, "s")
        step = value_in(parameters.step, "s")
        max_step = value_in(parameters.max_step, "s")
        if not (0 < step and 0 < period and 0 < max_step):
            raise ValueError(
                f"a transient of steps of {step:g} s, at most {max_step:g} s, "
                f"of periods of {period:g} s"
            )
        if parameters.periods < 2:
            raise ValueError(
                f"{parameters.periods} periods, where the last is read beside "
                "the one before it"
            )
        high_falls, high_rises, low_rises, low_falls = _windows(parameters)
        if not 0 <= high_falls < high_rises <= low_rises < low_falls <= period:
            raise ValueError(
                f"gates' edges at {high_falls:g}, {high_rises:g}, {low_rises:g} "
                f"and {low_falls:g} s, of a period of {period:g} s"
            )
        return Simulation(
            analyses=(Tran(step, parameters.periods * period, max_step_s=max_step),)
        )

    def extract(
        self,
        parameters: ConverterPeriodParameters,
        fixture: Fixture,
        results: Results,
    ) -> ConverterPeriodResult:
        read = _read(parameters, fixture, results)
        given = read.supply * analysis.integral(
            read.x, read.supplied, read.start, read.stop
        )
        passed_on = analysis.integral(
            read.x, read.lx * read.inductor, read.start, read.stop
        )
        drivers = read.supply * (
            analysis.integral(
                read.x, read.high, read.start, read.start + read.high_falls
            )
            + analysis.integral(
                read.x, read.high, read.start + read.high_rises, read.stop
            )
            + analysis.integral(
                read.x,
                read.low,
                read.start + read.low_rises,
                read.start + read.low_falls,
            )
        )
        average = (
            analysis.integral(read.x, read.inductor, read.start, read.stop)
            / read.period
        )
        before = (
            analysis.integral(
                read.x, read.inductor, read.start - read.period, read.start
            )
            / read.period
        )
        return ConverterPeriodResult(
            undershoot=Quantity(value=-float(np.min(read.lx[read.last])), unit="V"),
            rise_above_supply=Quantity(
                value=float(np.max(read.lx[read.last])) - read.supply, unit="V"
            ),
            energy=Quantity(value=given + drivers - passed_on, unit="J"),
            inductor_current=Quantity(value=average, unit="A"),
            inductor_minimum=Quantity(
                value=float(np.min(read.inductor[read.last])), unit="A"
            ),
            inductor_drift=Quantity(
                value=abs(average - before) / abs(average), unit="1"
            ),
        )

    def show(
        self,
        parameters: ConverterPeriodParameters,
        fixture: Fixture,
        results: Results,
        result: ConverterPeriodResult,
    ) -> shown.Figure:
        """The transient's lx, each period's negative least lx, gate drive
        (when saved), inductor current and last-period running energy loss on a
        shared time axis, opening on the last period and up to a tenth of a
        period before it."""
        read = _read(parameters, fixture, results)
        x_last = read.x[read.last]
        lx_last = read.lx[read.last]
        ind_last = read.inductor[read.last]

        idx_lx_min = int(np.argmin(lx_last))
        t_lx_min = float(x_last[idx_lx_min])
        idx_lx_max = int(np.argmax(lx_last))
        t_lx_max = float(x_last[idx_lx_max])
        lx_max = float(lx_last[idx_lx_max])
        idx_ind_min = int(np.argmin(ind_last))
        t_ind_min = float(x_last[idx_ind_min])

        x_axis = shown.axis("time", "s")
        period_refs = [
            shown.reference("x", read.start, ""),
            shown.reference("x", read.stop, ""),
        ]

        lx_markers: list[shown.Marker] = []
        if (
            result.HasField("rise_above_supply")
            and math.isfinite(lx_max)
            and math.isfinite(value_in(result.rise_above_supply, "V"))
        ):
            lx_markers.append(
                shown.marker(
                    t_lx_max,
                    lx_max,
                    "above supply",
                    "rise_above_supply",
                    value=result.rise_above_supply,
                )
            )
        lx_panel = shown.panel(
            x_axis,
            shown.axis(read.lx_net, "V"),
            [shown.curve(read.lx_net, read.x, read.lx)],
            markers=lx_markers,
            references=[
                shown.reference("y", 0.0, "vss"),
                shown.reference("y", read.supply, "supply"),
                shown.reference("x", read.start, "last period"),
                shown.reference("x", read.stop, ""),
            ],
        )

        has_undershoot = result.HasField("undershoot") and math.isfinite(
            value_in(result.undershoot, "V")
        )
        undershoot = (
            value_in(result.undershoot, "V")
            if has_undershoot
            else -float(lx_last[idx_lx_min])
        )
        u_times, u_values = _per_period_undershoot(
            read, parameters.periods, t_lx_min, undershoot
        )
        under_label = f"{read.lx_net} below vss"
        under_panel = shown.panel(
            x_axis,
            shown.axis(under_label, "V"),
            [shown.points(under_label, u_times, u_values)],
            markers=(
                [shown.marker(t_lx_min, undershoot, "undershoot", "undershoot")]
                if has_undershoot
                else []
            ),
            references=period_refs,
        )

        panels: list[shown.Panel] = [lx_panel, under_panel]
        fields: list[shown.FieldPlace] = []
        if has_undershoot:
            fields.append(shown.place("undershoot", 1, "y"))

        grounds = _grounds(fixture)
        high_gate = _source_voltage(
            read.result, fixture, parameters.high_gate, grounds, len(read.x)
        )
        low_gate = _source_voltage(
            read.result, fixture, parameters.low_gate, grounds, len(read.x)
        )
        gates_clause = ""
        if high_gate is not None and low_gate is not None:
            high_label, high_v = high_gate
            low_label, low_v = low_gate
            panels.append(
                shown.panel(
                    x_axis,
                    shown.axis("gate drive", "V"),
                    [
                        shown.curve(high_label, read.x, high_v),
                        shown.curve(low_label, read.x, low_v),
                    ],
                    references=period_refs,
                )
            )
            gates_clause = (
                f" {high_label} and {low_label} gate drive (hover reads {high_label});"
            )

        ind_panel_index = len(panels)
        has_avg = result.HasField("inductor_current") and math.isfinite(
            value_in(result.inductor_current, "A")
        )
        avg = (
            value_in(result.inductor_current, "A")
            if has_avg
            else analysis.integral(read.x, read.inductor, read.start, read.stop)
            / read.period
        )
        has_ind_min = result.HasField("inductor_minimum") and math.isfinite(
            value_in(result.inductor_minimum, "A")
        )
        ind_min = (
            value_in(result.inductor_minimum, "A")
            if has_ind_min
            else float(ind_last[idx_ind_min])
        )
        ind_curves = [shown.curve("inductor", read.x, read.inductor)]
        if math.isfinite(avg):
            ind_curves.append(
                shown.curve(
                    "last-period average",
                    [read.start, read.stop],
                    [avg, avg],
                )
            )
        ind_markers: list[shown.Marker] = []
        if has_ind_min:
            ind_markers.append(
                shown.marker(t_ind_min, ind_min, "minimum", "inductor_minimum")
            )
            fields.append(shown.place("inductor_minimum", ind_panel_index, "y"))
        if has_avg:
            ind_markers.append(
                shown.marker(read.stop, avg, "average", "inductor_current")
            )
            fields.append(shown.place("inductor_current", ind_panel_index, "y"))
        panels.append(
            shown.panel(
                x_axis,
                shown.axis("inductor current", "A"),
                ind_curves,
                markers=ind_markers,
                references=period_refs,
            )
        )

        en_panel_index = len(panels)
        en_time, running_energy = _running_energy(read)
        has_energy = result.HasField("energy") and math.isfinite(
            value_in(result.energy, "J")
        )
        en_markers: list[shown.Marker] = []
        if has_energy:
            energy = value_in(result.energy, "J")
            # Pin the final plotted point to `extract`'s own energy so the
            # curve ends at its marker even if summation order differs.
            running_energy[-1] = energy
            en_markers.append(shown.marker(read.stop, energy, "energy", "energy"))
            fields.append(shown.place("energy", en_panel_index, "y"))
        panels.append(
            shown.panel(
                x_axis,
                shown.axis("energy lost", "J"),
                [shown.curve("energy", en_time, running_energy)],
                markers=en_markers,
                references=period_refs,
            )
        )

        caption = (
            "The last period is marked at its start and end. Top to bottom: "
            f"{read.lx_net} against vss (0 V) and the supply with "
            f"rise_above_supply at its last-period peak; each period's "
            f"{under_label} ending at undershoot;{gates_clause} the inductor "
            "current with its last-period minimum and average (drawn across "
            "the last period); and the running energy lost in the last period "
            "from the supply and gate drivers less what passes to the "
            f"inductor, ending at energy. Each {under_label} point is the "
            f"negative of that period's least {read.lx_net} (how far "
            f"{read.lx_net} falls below vss; negative where it stays above)."
        )
        open_low = max(float(read.x[0]), read.start - _OPEN_LEAD * read.period)
        return shown.figure(
            panels,
            caption,
            fields,
            shared_x=True,
            open_x=shown.open_range(open_low, read.stop),
        )


if __name__ == "__main__":
    program.serve(ConverterPeriod())
