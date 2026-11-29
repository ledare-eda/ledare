# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""ComparatorCycles: a clocked comparator's cycles at a sequence of input
differences, a cycle each, as a SAR conversion steps its inputs: each
one's decision and its time, the inputs' difference at the clock's edge
and how far its kickback moves it, the outputs' and the precharged nets'
levels at the reset's end, the residual where an input repeats, and the
energy that it draws (comparator.py, which states its fixture, its
stimulus and its reading).

The stimulus is the type's (proposals/done/measurements.md, "The user's
decisions", 1): it drives its fixture's input sources through the
differences, and saves the precharged nets as probes, and nothing else.
It shows every cycle overlaid on time from the middle of the clock's
rising edge (`ComparatorCycles.show`): output separation, both outputs,
the lowest of any precharged nets, any nonzero pre-commit input kickback,
and running energy.
"""

from __future__ import annotations

import math

import numpy as np
import numpy.typing as npt

from ledare import analysis
from ledare.quantity.quantity import Quantity, value_in
from ledare.spec.conditions import Condition
from ledare.spec.measurements import comparator, program
from ledare.spec.measurements import figure as shown
from ledare.spec.measurements.comparator_cycles_pb2 import (
    ComparatorCycle,
    ComparatorCyclesParameters,
    ComparatorCyclesResult,
)
from ledare.spec.measurements.measurement_type import Fixture, Results, Simulation


def _reading(
    parameters: ComparatorCyclesParameters, fixture: Fixture
) -> comparator.Reading:
    """What the type reads of `fixture`: its roles, its clock and its
    supply's voltage."""
    comparator.check_reading(
        fixture,
        (
            parameters.positive_source,
            parameters.negative_source,
            parameters.positive_input,
            parameters.negative_input,
            parameters.positive_output,
            parameters.negative_output,
            *parameters.other_clocks,
        ),
    )
    return comparator.Reading(
        positive_input=parameters.positive_input,
        negative_input=parameters.negative_input,
        positive_output=parameters.positive_output,
        negative_output=parameters.negative_output,
        timing=comparator.clock(fixture, parameters.clock),
        supply=comparator.supply_voltage(fixture, parameters.supply),
    )


def _commit_fraction(parameters: ComparatorCyclesParameters) -> float:
    """The commit's fraction of the supply; raises ValueError for one that
    isn't more than 0 and less than a decision's half."""
    fraction = value_in(parameters.commit_fraction, "1")
    if not 0 < fraction < 0.5:
        raise ValueError(
            f"a commit at {fraction:g} of the supply, where a latch commits before "
            "its outputs are half the supply apart, a decision"
        )
    return fraction


def _read(
    parameters: ComparatorCyclesParameters, fixture: Fixture, results: Results
) -> tuple[comparator.Reading, comparator.CyclesData]:
    """Reads the transient's waveforms and per-cycle figures, shared by
    `extract` and `show`."""
    (result,) = results.sessions[0]
    reading = _reading(parameters, fixture)
    data = comparator.read_cycles(
        result,
        fixture,
        reading,
        [value_in(d, "V") for d in parameters.differences],
        supply=parameters.supply,
        clocks=(parameters.clock, *parameters.other_clocks),
        precharged=parameters.precharged,
        commit_fraction=_commit_fraction(parameters),
    )
    return reading, data


def _slice(
    t: npt.NDArray[np.float64],
    y: npt.NDArray[np.float64],
    start: float,
    stop: float,
) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]:
    """The samples of `(t, y)` on `[start, stop]`, with `start` and `stop`
    interpolated linearly at the ends as `analysis.value_at` reads them."""
    inside = (t > start) & (t < stop)
    xs = np.concatenate(([start], t[inside], [stop]))
    ys = np.concatenate(
        (
            [analysis.value_at(t, y, start)],
            y[inside],
            [analysis.value_at(t, y, stop)],
        )
    )
    return xs, ys


def _lowest_precharged(
    t: npt.NDArray[np.float64],
    precharged: tuple[tuple[str, npt.NDArray[np.float64]], ...],
    start: float,
    reset_end: float,
    stop: float,
) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]:
    """Lower envelope of linearly interpolated `precharged` nets over
    `[start, stop]`, including `reset_end` (by Python `min` order as
    `extract` uses) and every crossing where the lowest net changes."""
    inside = (t > start) & (t < stop)
    xs = np.concatenate(([start], t[inside], [stop]))
    if not np.any(xs == reset_end):
        xs = np.insert(xs, int(np.searchsorted(xs, reset_end)), reset_end)
    sampled = [np.interp(xs, t, level) for _, level in precharged]
    if len(sampled) == 1:
        return xs, sampled[0]
    # Matches Python `min` across `precharged` in order, including NaN: a
    # subsequent probe replaces `lowest` only where strictly smaller.
    lowest = sampled[0].copy()
    for arr in sampled[1:]:
        lowest = np.where(arr < lowest, arr, lowest)
    extra_x: list[float] = []
    extra_y: list[float] = []
    for p in range(len(sampled)):
        for q in range(p + 1, len(sampled)):
            diff = sampled[p] - sampled[q]
            cross_idx = np.flatnonzero(
                ((diff[:-1] < 0.0) & (diff[1:] > 0.0))
                | ((diff[:-1] > 0.0) & (diff[1:] < 0.0))
            )
            for idx in cross_idx:
                i = int(idx)
                da = float(diff[i])
                db = float(diff[i + 1])
                u = da / (da - db)
                x0 = float(xs[i])
                x1 = float(xs[i + 1])
                xc = x0 + (x1 - x0) * u
                if not (x0 < xc < x1):
                    continue
                vals = [
                    float(arr[i]) + (float(arr[i + 1]) - float(arr[i])) * u
                    for arr in sampled
                ]
                yc = min(vals)
                if math.isfinite(yc) and (yc == vals[p] or yc == vals[q]):
                    extra_x.append(xc)
                    extra_y.append(yc)
    if not extra_x:
        return xs, lowest
    order = np.argsort(extra_x)
    merged_x: list[float] = []
    merged_y: list[float] = []
    for k in order:
        xc = extra_x[int(k)]
        yc = extra_y[int(k)]
        if not merged_x or xc > merged_x[-1]:
            merged_x.append(xc)
            merged_y.append(yc)
    pos = np.searchsorted(xs, merged_x)
    return np.insert(xs, pos, merged_x), np.insert(lowest, pos, merged_y)


def _magnitude_with_zeros(
    xs: npt.NDArray[np.float64],
    signed: npt.NDArray[np.float64],
) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]:
    """`|signed|` on `xs`, inserting `(x_0, 0.0)` wherever linearly
    interpolated `signed` changes sign between adjacent samples."""
    mag = np.abs(signed)
    cross_idx = np.flatnonzero(
        ((signed[:-1] < 0.0) & (signed[1:] > 0.0))
        | ((signed[:-1] > 0.0) & (signed[1:] < 0.0))
    )
    if cross_idx.size == 0:
        return xs, mag
    zeros: list[float] = []
    for idx in cross_idx:
        i = int(idx)
        a = float(signed[i])
        b = float(signed[i + 1])
        x0 = float(xs[i])
        x1 = float(xs[i + 1])
        xc = x0 + (x1 - x0) * (a / (a - b))
        if x0 < xc < x1:
            zeros.append(xc)
    if not zeros:
        return xs, mag
    pos = np.searchsorted(xs, zeros)
    return np.insert(xs, pos, zeros), np.insert(mag, pos, 0.0)


def _kickback_peak_time(
    t: npt.NDArray[np.float64],
    inputs: npt.NDArray[np.float64],
    start: float,
    committed: float,
    at_edge: float,
) -> float:
    """Instant of the candidate that `extract`'s `kickback` took: the sampled
    peak in `[start, committed]` (or `start` when none), else `committed` if
    its interpolated magnitude is strictly greater."""
    before = (t >= start) & (t <= committed)
    if np.any(before):
        sample_t = t[before]
        sample_mag = np.abs(inputs[before] - at_edge)
        sample_peak = float(np.max(sample_mag))
        sample_at = float(sample_t[int(np.argmax(sample_mag))])
    else:
        sample_peak = 0.0
        sample_at = start
    end_mag = abs(analysis.value_at(t, inputs, committed) - at_edge)
    return committed if end_mag > sample_peak else sample_at


def _running_integral(
    t: npt.NDArray[np.float64],
    y: npt.NDArray[np.float64],
    start: float,
    stop: float,
) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]:
    """The abscissae on `[start, stop]` and the running trapezoidal integral
    of `y` from `start` up to each, by the same trapezoids and interpolated
    endpoints as `analysis.integral`."""
    xs, ys = _slice(t, y, start, stop)
    trapezoids = np.diff(xs) * (ys[1:] + ys[:-1]) / 2
    cumulative = np.concatenate(([0.0], np.cumsum(trapezoids)))
    return xs, cumulative


class ComparatorCycles:
    """A clocked comparator's cycles at its parameters' differences."""

    parameters = ComparatorCyclesParameters
    result = ComparatorCyclesResult

    def plan(
        self,
        parameters: ComparatorCyclesParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        reading = _reading(parameters, fixture)
        _commit_fraction(parameters)
        for probe in parameters.precharged:
            fixture.probe(probe)
        differences = comparator.differences_given(
            [value_in(d, "V") for d in parameters.differences]
        )
        return Simulation(
            analyses=(
                comparator.transient(
                    reading.timing,
                    len(differences),
                    value_in(parameters.max_step, "s")
                    if parameters.HasField("max_step")
                    else None,
                    parameters.gear,
                ),
            ),
            probes=tuple(probe.name for probe in parameters.precharged),
            drives=comparator.stepped(
                fixture,
                parameters.positive_source,
                parameters.negative_source,
                differences,
                reading.timing,
            ),
        )

    def extract(
        self,
        parameters: ComparatorCyclesParameters,
        fixture: Fixture,
        results: Results,
    ) -> ComparatorCyclesResult:
        _, data = _read(parameters, fixture, results)
        found = data.cycles

        def volts(value: float) -> Quantity:
            return Quantity(value=value, unit="V")

        return ComparatorCyclesResult(
            cycles=[
                ComparatorCycle(
                    input_difference=volts(cycle.input_difference),
                    input_at_edge=volts(cycle.input_at_edge),
                    decision=cycle.decision,
                    decision_time=Quantity(value=cycle.decision_time, unit="s"),
                    reset_high=volts(cycle.reset_high),
                    reset_low=volts(cycle.reset_low),
                    precharge_level=None
                    if cycle.precharge is None
                    else volts(cycle.precharge),
                    kickback=volts(cycle.kickback),
                    residual=None if cycle.residual is None else volts(cycle.residual),
                    residual_magnitude=None
                    if cycle.residual is None
                    else volts(abs(cycle.residual)),
                    energy=Quantity(value=cycle.energy, unit="J"),
                    decided=cycle.decided,
                )
                for cycle in found
            ],
            residuals={
                str(k): volts(cycle.residual)
                for k, cycle in enumerate(found)
                if cycle.residual is not None
            },
        )

    def show(
        self,
        parameters: ComparatorCyclesParameters,
        fixture: Fixture,
        results: Results,
        result: ComparatorCyclesResult,
    ) -> shown.Figure:
        """Every cycle overlaid on time from the middle of the clock's rising
        edge, with keyed curves and markers for output separation, both
        outputs, the lowest of any precharged nets, any nonzero pre-commit
        input kickback, and running energy."""
        reading, data = _read(parameters, fixture, results)
        timing = reading.timing
        period = timing.period
        supplied = reading.supply
        half_supply = supplied / 2
        t = data.time
        pos_out = fixture.net(parameters.positive_output)
        neg_out = fixture.net(parameters.negative_output)
        has_precharged = bool(data.precharged)
        # Omit the kickback panel when every cycle's kickback is zero: an
        # ideally driven input cannot be kicked, so the panel would only show
        # a flat zero.
        has_kickback = any(value_in(c.kickback, "V") != 0.0 for c in result.cycles)

        sep_curves: list[shown.Curve] = []
        sep_markers: list[shown.Marker] = []
        out_curves: list[shown.Curve] = []
        out_markers: list[shown.Marker] = []
        pre_curves: list[shown.Curve] = []
        pre_markers: list[shown.Marker] = []
        kb_curves: list[shown.Curve] = []
        kb_markers: list[shown.Marker] = []
        en_curves: list[shown.Curve] = []
        en_markers: list[shown.Marker] = []

        for k, (cycle, start, committed, result_cycle) in enumerate(
            zip(data.cycles, data.rising, data.committed, result.cycles, strict=True)
        ):
            key = str(k)
            edge_middle = start + timing.edge / 2
            cycle_start = start - period / 2
            cycle_end = cycle_start + period
            reset_end_rel = (start - timing.edge) - edge_middle

            inside = (t > cycle_start) & (t < cycle_end)
            cycle_t = np.concatenate(([cycle_start], t[inside], [cycle_end]))
            dt = cycle_t - edge_middle

            def on_cycle(signal: npt.NDArray[np.float64]) -> npt.NDArray[np.float64]:
                return np.concatenate(
                    (
                        [analysis.value_at(t, signal, cycle_start)],
                        signal[inside],
                        [analysis.value_at(t, signal, cycle_end)],
                    )
                )

            sep_curves.append(
                shown.curve(
                    f"cycle {k}",
                    dt,
                    on_cycle(data.separation),
                    collection="cycles",
                    key=key,
                )
            )
            decision_time = value_in(result_cycle.decision_time, "s")
            if math.isfinite(decision_time):
                sep_markers.append(
                    shown.marker(
                        decision_time,
                        half_supply,
                        f"cycle {k}",
                        "cycles.decision_time",
                        key=key,
                    )
                )

            # Emit positive_output first so the crosshair readout tracks it.
            out_curves.append(
                shown.curve(
                    pos_out, dt, on_cycle(data.outp), collection="cycles", key=key
                )
            )
            out_curves.append(
                shown.curve(
                    neg_out, dt, on_cycle(data.outn), collection="cycles", key=key
                )
            )
            reset_high = value_in(result_cycle.reset_high, "V")
            if math.isfinite(reset_high):
                out_markers.append(
                    shown.marker(
                        reset_end_rel,
                        reset_high,
                        f"cycle {k} high",
                        "cycles.reset_high",
                        key=key,
                    )
                )
            reset_low = value_in(result_cycle.reset_low, "V")
            if math.isfinite(reset_low):
                out_markers.append(
                    shown.marker(
                        reset_end_rel,
                        reset_low,
                        f"cycle {k} low",
                        "cycles.reset_low",
                        key=key,
                    )
                )

            if has_precharged:
                pre_t, pre_low = _lowest_precharged(
                    t,
                    data.precharged,
                    cycle_start,
                    start - timing.edge,
                    cycle_end,
                )
                pre_curves.append(
                    shown.curve(
                        f"cycle {k}",
                        pre_t - edge_middle,
                        pre_low,
                        collection="cycles",
                        key=key,
                    )
                )
                if result_cycle.HasField("precharge_level"):
                    precharge = value_in(result_cycle.precharge_level, "V")
                    if math.isfinite(precharge):
                        pre_markers.append(
                            shown.marker(
                                reset_end_rel,
                                precharge,
                                f"cycle {k}",
                                "cycles.precharge_level",
                                key=key,
                            )
                        )

            if has_kickback:
                kb_t, kb_in = _slice(t, data.inputs, start, committed)
                kb_t, kb_mag = _magnitude_with_zeros(kb_t, kb_in - cycle.input_at_edge)
                kb_curves.append(
                    shown.curve(
                        f"cycle {k}",
                        kb_t - edge_middle,
                        kb_mag,
                        collection="cycles",
                        key=key,
                    )
                )
                kickback = value_in(result_cycle.kickback, "V")
                if math.isfinite(kickback):
                    peak_t = _kickback_peak_time(
                        t, data.inputs, start, committed, cycle.input_at_edge
                    )
                    kb_markers.append(
                        shown.marker(
                            peak_t - edge_middle,
                            kickback,
                            f"cycle {k}",
                            "cycles.kickback",
                            key=key,
                        )
                    )

            _, charge = _running_integral(t, data.drawn, cycle_start, cycle_end)
            running_energy = supplied * charge
            energy = value_in(result_cycle.energy, "J")
            # Pin the final plotted point to `extract`'s own energy so the
            # curve ends at its marker even if summation order differs.
            running_energy[-1] = energy
            en_curves.append(
                shown.curve(
                    f"cycle {k}", dt, running_energy, collection="cycles", key=key
                )
            )
            if math.isfinite(energy):
                en_markers.append(
                    shown.marker(
                        float(dt[-1]),
                        energy,
                        f"cycle {k}",
                        "cycles.energy",
                        key=key,
                    )
                )

        x = shown.axis("time from clock rise", "s")
        panels = [
            shown.panel(
                x,
                shown.axis("output separation", "V"),
                sep_curves,
                markers=sep_markers,
                references=[
                    shown.reference("y", half_supply, "half supply"),
                    shown.reference("x", 0.0, "clock edge"),
                ],
            ),
            shown.panel(
                x,
                shown.axis("outputs", "V"),
                out_curves,
                markers=out_markers,
            ),
        ]
        fields = [
            shown.place("cycles.decision_time", 0, "x"),
            shown.place("cycles.reset_high", 1, "y"),
            shown.place("cycles.reset_low", 1, "y"),
        ]
        if has_precharged:
            panels.append(
                shown.panel(
                    x,
                    shown.axis("lowest precharged net", "V"),
                    pre_curves,
                    markers=pre_markers,
                )
            )
            if all(c.HasField("precharge_level") for c in result.cycles):
                fields.append(shown.place("cycles.precharge_level", 2, "y"))
        if has_kickback:
            kb_panel = len(panels)
            panels.append(
                shown.panel(
                    x,
                    shown.axis("input kickback", "V"),
                    kb_curves,
                    markers=kb_markers,
                )
            )
            fields.append(shown.place("cycles.kickback", kb_panel, "y"))
        en_panel = len(panels)
        panels.append(
            shown.panel(
                x,
                shown.axis("energy taken", "J"),
                en_curves,
                markers=en_markers,
            )
        )
        fields.append(shown.place("cycles.energy", en_panel, "y"))

        precharged_clause = ""
        if has_precharged:
            probe_names = ", ".join(name for name, _ in data.precharged)
            subject = (
                probe_names
                if len(data.precharged) == 1
                else f"the lowest of {probe_names}"
            )
            precharged_clause = f" {subject} with precharge_level at the reset's end;"
        kickback_clause = (
            " input kickback |Δv_in| from the clock's rising edge until commit"
            " or evaluation end, peaking at kickback;"
            if has_kickback
            else ""
        )
        clock_word = "clocks" if parameters.other_clocks else "clock"
        caption = (
            "Each cycle is aligned to the middle of the clock's rising edge "
            "(0 s). Top to bottom: output separation "
            f"|v({pos_out}) − v({neg_out})| with decision_time at its first "
            f"rising crossing of half the supply in evaluation; {pos_out} and "
            f"{neg_out} (hover reads {pos_out}) with reset_high and reset_low "
            f"an edge before the clock rises;{precharged_clause}"
            f"{kickback_clause} and running energy from the supply and "
            f"{clock_word} ending at energy."
        )
        return shown.figure(panels, caption, fields, shared_x=True)


if __name__ == "__main__":
    program.serve(ComparatorCycles())
