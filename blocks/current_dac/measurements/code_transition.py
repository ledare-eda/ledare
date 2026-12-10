# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""CodeTransition, the current DAC's own measurement type: an update of a
current-steering DAC's code into its receiver, against an operating point
of the final code with the same receiver: its error and residual charge at
times after the last edge, its settling into a band, its control drivers'
energy and its reference input's kick.

The fixture is CodeTransfer's (code_transfer.py), its receiver's. The
update is the type's: it drives each control from its level at the code
before to its level at the code after, each ramping in `rise` after a hold
of twenty ramps, the complements `skew` later, and the final code's
operating point at its levels, so that the drive and the reading can't
disagree on when the edges end (decisions/specs.md, "A source's waveform in
a transient that its bench fixes is its fixture's, ..."). One user
(proposals/done/measurements.md, "Custom types"; decisions/specs.md,
"CurrentSettling is no library type, ..."). It shows the signed differential
error, the error magnitude, the reference input's departure, the drivers'
running energy, and the running residual charge (`CodeTransition.show`).
"""

from __future__ import annotations

import math
from collections.abc import Sequence

import numpy as np
import numpy.typing as npt

from blocks.current_dac.measurements import code_transition_pb2
from blocks.current_dac.measurements.code_transfer import (
    check_code,
    codes,
    driven,
    high,
    levels,
)
from blocks.current_dac.measurements.code_transition_pb2 import CodeTransitionParameters
from ledare.quantity.quantity import Quantity, value_in
from ledare.spec.measurements import analysis, program
from ledare.spec.measurements import figure as shown
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Op,
    Results,
    Simulation,
    Tran,
    drive,
)

# The longest internal step of a transition's transient: a thousandth of
# the observation window, but no more than the 600 ps whose refinement to
# 50 ps decisions/blocks.md records ("The current-steering DAC opens ..."),
# so that a longer window doesn't coarsen it.
MAX_STEP_S = 600e-12


def edges(rise_s: float, skew_s: float) -> tuple[float, float]:
    """When a transition's true controls start their edges, after a hold
    of twenty edge times and the skew, and when the later edges end, in
    seconds."""
    start = 20 * rise_s + abs(skew_s)
    end = start + max(0.0, skew_s) + rise_s
    return start, end


def code_transition(
    before_code: int,
    after_code: int,
    time: np.ndarray,
    outp_a: np.ndarray,
    outn_a: np.ndarray,
    bias_voltage_v: np.ndarray,
    final_differential_a: float,
    reference_a: float,
    drive_energy_j: float = 0.0,
    sample_s: Sequence[float] = (),
    band_lsb: float | None = None,
) -> code_transition_pb2.CodeTransition:
    """An update from `before_code` to `after_code`, from its waveforms:
    `time` in seconds from the end of the last digital edge, the output
    currents `outp_a` and `outn_a`, positive into the block, and the
    reference input's `bias_voltage_v`, against the final code's
    differential current at its own operating point, `final_differential_a`,
    in LSB of twice `reference_a`. Its error and residual charge at each of
    `sample_s`, which must be in the observation window, and its settling
    into `band_lsb`, which must be finite and positive. Raises ValueError
    for waveforms that don't cross the end of the edges or have values
    that aren't finite, and for a reference, a final current or a drive
    energy that isn't finite, a negative energy or a reference that isn't
    positive."""
    if not math.isfinite(reference_a) or reference_a <= 0:
        raise ValueError("reference_a must be finite and positive")
    if not math.isfinite(final_differential_a):
        raise ValueError("final_differential_a must be finite")
    if not math.isfinite(drive_energy_j) or drive_energy_j < 0:
        raise ValueError("drive_energy must be finite and nonnegative")
    if (
        time.ndim != 1
        or len(time) < 2
        or not np.all(np.isfinite(time))
        or not np.all(np.diff(time) > 0)
        or time[0] > 0
        or time[-1] < 0
    ):
        raise ValueError("time must increase across the end of the digital edges")
    for vector in (outp_a, outn_a, bias_voltage_v):
        if vector.shape != time.shape or not np.all(np.isfinite(vector)):
            raise ValueError("transition vectors must be finite and match time")
    last = float(time[-1])
    for after_s in sample_s:
        if (
            not math.isfinite(after_s)
            or after_s < 0
            or (after_s > last and not math.isclose(after_s, last, rel_tol=1e-12))
        ):
            raise ValueError("after_s must be within the observation window")
    if band_lsb is not None and (not math.isfinite(band_lsb) or band_lsb <= 0):
        raise ValueError("tolerance_lsb must be finite and positive")
    differential = outp_a - outn_a
    transition = code_transition_pb2.CodeTransition(
        before_code=before_code,
        after_code=after_code,
        time=time,
        differential=differential,
        bias_voltage=bias_voltage_v,
        final_differential=Quantity(value=final_differential_a, unit="A"),
        drive_energy=Quantity(value=drive_energy_j, unit="J"),
        bias_kick=Quantity(
            value=float(np.max(np.abs(bias_voltage_v - bias_voltage_v[0]))),
            unit="V",
        ),
    )
    for after_s in sample_s:
        measured = analysis.value_at(time, differential, after_s)
        error = (measured - final_differential_a) / (2 * reference_a)
        transition.error.add(value=error, unit="LSB")
        transition.absolute_error.add(value=abs(error), unit="LSB")
        transition.residual_charge.add(
            value=analysis.integral(
                time, differential - final_differential_a, 0.0, after_s
            ),
            unit="C",
        )
    if band_lsb is not None:
        transition.settling.CopyFrom(
            Quantity(
                value=analysis.settling_time(
                    time,
                    differential,
                    final_differential_a,
                    band_lsb * 2 * reference_a,
                ),
                unit="s",
            )
        )
    return transition


def _seconds(field: Quantity, parameters: CodeTransitionParameters, name: str) -> float:
    """The time `field` of `parameters`, `name`, in seconds, 0 where unset."""
    return value_in(field, "s") if parameters.HasField(name) else 0.0


def _read(
    parameters: CodeTransitionParameters,
    fixture: Fixture,
    results: Results,
) -> tuple[
    npt.NDArray[np.float64],
    npt.NDArray[np.float64],
    npt.NDArray[np.float64],
    npt.NDArray[np.float64],
    npt.NDArray[np.float64],
    float,
    float,
    float,
    list[npt.NDArray[np.float64]],
    tuple[float, ...],
    float | None,
]:
    """The raw and edge-aligned times, output currents, bias voltage, final
    differential current, reference current, supply level, nonnegative
    driver currents, sample times and settling band, shared by `extract`
    and `show`."""
    rise_s = value_in(parameters.rise, "s")
    skew_s = _seconds(parameters.skew, parameters, "skew")
    _, end = edges(rise_s, skew_s)
    (result,) = results.sessions[0]
    (final,) = results.sessions[1]
    target = final.scalar_i(parameters.outp.name) - final.scalar_i(parameters.outn.name)
    # A rail driver takes charge from its supply on a rising edge, and
    # dumps discharge to ground rather than recovering it. Net signed
    # charge, or an ideal source's PWL voltage times current, would
    # credit that discharge against the driver's actual supply cost.
    drivers = [parameters.supply.name, *(c.name for c in parameters.controls)]
    drawn = [np.maximum(-np.real(result.i(source)), 0.0) for source in drivers]
    return (
        result.x,
        result.x - end,
        np.real(result.i(parameters.outp.name)).astype(np.float64),
        np.real(result.i(parameters.outn.name)).astype(np.float64),
        np.real(result.v(fixture.net(parameters.input))).astype(np.float64),
        target,
        value_in(parameters.reference, "A"),
        high(fixture, parameters.supply),
        drawn,
        tuple(value_in(sample, "s") for sample in parameters.samples),
        value_in(parameters.band, "LSB") if parameters.HasField("band") else None,
    )


def _slice(
    t: npt.NDArray[np.float64],
    y: npt.NDArray[np.float64],
    lo: float,
    hi: float,
    extra_x: Sequence[float] = (),
) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]:
    """The samples of `(t, y)` on `[lo, hi]`, with `lo`, `hi` and any
    `extra_x` inside interpolated linearly as `analysis.value_at` reads
    them."""
    if lo >= hi:
        return np.array([lo], dtype=np.float64), np.array(
            [analysis.value_at(t, y, lo)], dtype=np.float64
        )
    inside = (t > lo) & (t < hi)
    extras = [x for x in extra_x if math.isfinite(x) and lo < x < hi]
    if extras:
        xs = np.unique(np.concatenate(([lo], t[inside], extras, [hi])))
    else:
        xs = np.concatenate(([lo], t[inside], [hi]))
    return xs, np.interp(xs, t, y)


def _magnitude(
    x: npt.NDArray[np.float64],
    y: npt.NDArray[np.float64],
) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]:
    """`(x, |y|)` with a vertex `(x_0, 0.0)` between each two neighbouring
    samples of opposite signs, at their line's zero, so that the drawn
    magnitude passes through 0 where the signed curve does."""
    at = np.flatnonzero(y[:-1] * y[1:] < 0)
    if len(at) == 0:
        return x, np.abs(y)
    zeros = x[at] - y[at] * (x[at + 1] - x[at]) / (y[at + 1] - y[at])
    # A zero that rounds onto one of its two samples adds no vertex.
    inside = (x[at] < zeros) & (zeros < x[at + 1])
    at, zeros = at[inside], zeros[inside]
    return (
        np.insert(x, at + 1, zeros),
        np.insert(np.abs(y), at + 1, 0.0),
    )


# Opening y scale multiples: 3 times the band or error scale on the signed
# and magnitude error panels so ±band and sampled limits read clear of the
# frame edges and switching spikes stay a "show all" away; 1.25 times the
# driver energy's peak so the curve's shape reads and a distant budget sits
# at the torn top edge.
_ERROR_OPEN_FACTOR = 3.0
_ENERGY_OPEN_FACTOR = 1.25


def _min_abs_on_interval(
    x: npt.NDArray[np.float64],
    y: npt.NDArray[np.float64],
    lo: float,
    hi: float,
) -> float:
    """Smallest `|y|` of the piecewise-linear curve `(x, y)` on `[lo, hi]`,
    returning `0.0` if any segment crosses or touches zero."""
    _, ys = _slice(x, y, lo, hi)
    if len(ys) == 0:
        return 0.0
    if len(ys) >= 2 and bool(np.any(ys[:-1] * ys[1:] <= 0.0)):
        return 0.0
    return float(np.min(np.abs(ys)))


def _running_integral(
    t: npt.NDArray[np.float64],
    y: npt.NDArray[np.float64],
    start: float,
    stop: float,
    extra_x: Sequence[float] = (),
) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]:
    """The abscissae on `[start, stop]` (including any `extra_x` inside)
    and the running trapezoidal integral of `y` from `start` up to each, by
    the same trapezoids and interpolated endpoints as `analysis.integral`."""
    xs, ys = _slice(t, y, start, stop, extra_x)
    trapezoids = np.diff(xs) * (ys[1:] + ys[:-1]) / 2
    cumulative = np.concatenate(([0.0], np.cumsum(trapezoids)))
    return xs, cumulative


class CodeTransition:
    """An update's transient, its controls driven from code to code, and
    the final code's operating point, read as one transition."""

    parameters = CodeTransitionParameters
    result = code_transition_pb2.CodeTransition

    def plan(
        self,
        parameters: CodeTransitionParameters,
        fixture: Fixture,
    ) -> tuple[Simulation, Simulation]:
        """The update's transient, from the start through the observation
        after the later edges, and the final code's operating point, named
        by their codes, as "code 0 to 4095" and "code 4095"; raises
        RoleError where a role names what the fixture lacks, and ValueError
        for codes that are the same or of no code, a ramp or an observation
        that isn't positive, or a longest step that isn't."""
        count = codes(parameters.controls)
        for control in parameters.controls:
            fixture.source(control)
        for ammeter in (parameters.outp, parameters.outn):
            fixture.source(ammeter)
        fixture.net(parameters.input)
        check_code(parameters.before, count)
        check_code(parameters.after, count)
        if parameters.before == parameters.after:
            raise ValueError("a transition needs different codes")
        rise_s = value_in(parameters.rise, "s")
        observe_s = value_in(parameters.observe, "s")
        skew_s = _seconds(parameters.skew, parameters, "skew")
        if not all(math.isfinite(t) and t > 0 for t in (rise_s, observe_s)):
            raise ValueError("rise and observe must be finite and positive")
        if not math.isfinite(skew_s):
            raise ValueError("skew must be finite")
        maximum = min(observe_s / 1000, MAX_STEP_S)
        if parameters.HasField("max_step"):
            max_step_s = value_in(parameters.max_step, "s")
            if not math.isfinite(max_step_s) or max_step_s <= 0:
                raise ValueError("max_step must be finite and positive")
            maximum = min(maximum, max_step_s)
        level = high(fixture, parameters.supply)
        start, end = edges(rise_s, skew_s)
        controls = len(parameters.controls)
        initial = levels(parameters.before, controls, level)
        final = levels(parameters.after, controls, level)
        ramps = []
        for index, control in enumerate(parameters.controls):
            # A complement's edge `skew` after its true control's.
            edge = start + (skew_s if index % 2 else 0.0)
            ramps.append(
                drive(
                    control,
                    initial[index],
                    transient=[
                        (0.0, initial[index]),
                        (edge, initial[index]),
                        (edge + rise_s, final[index]),
                    ],
                )
            )
        method = "trapezoidal" if parameters.trapezoidal else "gear"
        return (
            Simulation(
                analyses=(
                    Tran(
                        min(rise_s / 50, maximum),
                        end + observe_s,
                        maximum,
                        method=method,
                    ),
                ),
                drives=tuple(ramps),
                name=f"code {parameters.before} to {parameters.after}",
            ),
            Simulation(
                analyses=(Op(),),
                drives=driven(parameters.controls, parameters.after, level),
                name=f"code {parameters.after}",
            ),
        )

    def extract(
        self,
        parameters: CodeTransitionParameters,
        fixture: Fixture,
        results: Results,
    ) -> code_transition_pb2.CodeTransition:
        (
            raw_time,
            time,
            outp_a,
            outn_a,
            bias_voltage_v,
            target,
            reference_a,
            supply_v,
            drawn,
            sample_s,
            band_lsb,
        ) = _read(parameters, fixture, results)
        charge = sum(
            analysis.integral(
                raw_time,
                current,
                float(raw_time[0]),
                float(raw_time[-1]),
            )
            for current in drawn
        )
        return code_transition(
            parameters.before,
            parameters.after,
            time,
            outp_a,
            outn_a,
            bias_voltage_v,
            target,
            reference_a,
            supply_v * charge,
            sample_s,
            band_lsb,
        )

    def show(
        self,
        parameters: CodeTransitionParameters,
        fixture: Fixture,
        results: Results,
        result: code_transition_pb2.CodeTransition,
    ) -> shown.Figure:
        """Five uncropped panels over time from the end of the last digital
        edge: the signed differential error (placing `settling` on x, opening
        on the edge and settling in x and on ±3 times a scale in y: the band
        or the sample errors, or the smallest `|error|` on that x interval
        where that is larger), the error magnitude across the whole window
        (placing `absolute_error` on y, opening on 0 to 3 times a scale: the
        larger of the band and sample magnitudes, or the smallest `|error|`
        across the window where that is larger), the reference input's departure (placing
        `bias_kick` on y, opening x on its decay), the drivers' running energy
        ending at `drive_energy` (opening y on 0 to 1.25 times its peak), and
        the running residual charge from 0 s with `residual_charge` on y."""
        (
            raw_time,
            time,
            outp_a,
            outn_a,
            bias_voltage_v,
            target,
            reference_a,
            supply_v,
            drawn,
            sample_s,
            band_lsb,
        ) = _read(parameters, fixture, results)
        rise_s = value_in(parameters.rise, "s")
        skew_s = _seconds(parameters.skew, parameters, "skew")
        edge_span = rise_s + abs(skew_s)
        input_net = fixture.net(parameters.input)
        t_start, t_end = float(time[0]), float(time[-1])
        obs_end = max([t_end, *sample_s])
        distinct_samples = tuple(dict.fromkeys(sample_s))

        differential = outp_a - outn_a
        signed_err = (differential - target) / (2.0 * reference_a)
        has_settling = result.HasField("settling")
        settling_s = value_in(result.settling, "s") if has_settling else math.nan
        finite_settling = has_settling and math.isfinite(settling_s)

        x_axis = shown.axis("time from last edge", "s")
        fields: list[shown.FieldPlace] = []

        # Panel 0: full signed differential error over the whole observation,
        # placing `settling` on x and opening on the edge and settling in x
        # and in y on ±3 times a scale: the band (or sample errors when no band
        # is set), or the smallest `|error|` on that x interval where larger.
        err_extra = [settling_s] if finite_settling else []
        s_x, s_y = _slice(time, signed_err, t_start, obs_end, err_extra)
        if finite_settling:
            t_open_hi = min(obs_end, max(5.0 * edge_span, 2.5 * settling_s))
        else:
            t_open_hi = min(obs_end, 10.0 * edge_span)
        if t_open_hi >= 0.85 * obs_end:
            t_open_hi = obs_end
        t_open_lo = max(
            t_start, -edge_span - max(edge_span, 0.1 * max(t_open_hi, edge_span))
        )
        if finite_settling:
            t_open_lo = min(t_open_lo, settling_s)
            t_open_hi = max(t_open_hi, settling_s)
        if t_open_lo < t_open_hi and not (
            t_open_lo <= t_start and t_open_hi >= obs_end
        ):
            p0_open_x: shown.OpenRange | None = shown.open_range(t_open_lo, t_open_hi)
            p0_x_lo, p0_x_hi = t_open_lo, t_open_hi
        else:
            p0_open_x = None
            p0_x_lo, p0_x_hi = t_start, obs_end

        p0_refs: list[shown.Reference] = []
        if band_lsb is not None:
            p0_refs.append(shown.reference("y", band_lsb, f"±{band_lsb:g} LSB"))
            p0_refs.append(shown.reference("y", -band_lsb, ""))
        else:
            p0_refs.append(shown.reference("y", 0.0, "0 LSB"))
        if t_start < 0.0 < obs_end:
            p0_refs.append(shown.reference("x", 0.0, "last edge"))
        p0_markers: list[shown.Marker] = []
        signed_at_settling = math.nan
        if has_settling:
            fields.append(shown.place("settling", 0, "x"))
            if finite_settling:
                signed_at_settling = (
                    analysis.value_at(time, differential, settling_s) - target
                ) / (2.0 * reference_a)
                p0_markers.append(
                    shown.marker(settling_s, signed_at_settling, "settling", "settling")
                )
        if band_lsb is not None:
            p0_anchors = [band_lsb]
            if finite_settling and math.isfinite(signed_at_settling):
                p0_anchors.append(abs(signed_at_settling))
            p0_base = max(p0_anchors)
        else:
            p0_anchors = [
                abs(value_in(err_q, "LSB"))
                for err_q in result.error
                if math.isfinite(value_in(err_q, "LSB"))
            ]
            p0_base = max(p0_anchors, default=0.0)
        if p0_base > 0.0:
            p0_scale = max(p0_base, _min_abs_on_interval(s_x, s_y, p0_x_lo, p0_x_hi))
            p0_hi = _ERROR_OPEN_FACTOR * p0_scale
            p0_open_y: shown.OpenRange | None = (
                shown.open_range(-p0_hi, p0_hi) if math.isfinite(p0_hi) else None
            )
        else:
            p0_open_y = None

        # Panel 1: error magnitude across the whole observation window, with
        # zero crossings inserted before taking the magnitude, unlabelled
        # references for the settling band and every distinct sample time,
        # whole x, and opening y on 0 to 3 times a scale: the larger of the
        # band and sample magnitudes, or the smallest `|error|` across the
        # window where larger.
        m_x, m_signed = _slice(time, signed_err, t_start, obs_end, sample_s)
        m_x, m_y = _magnitude(m_x, m_signed)
        p1_refs: list[shown.Reference] = []
        if band_lsb is not None:
            p1_refs.append(shown.reference("y", band_lsb, ""))
        for after_s in distinct_samples:
            p1_refs.append(shown.reference("x", after_s, ""))
        p1_markers: list[shown.Marker] = []
        if result.absolute_error:
            fields.append(shown.place("absolute_error", 1, "y"))
            for i, (after_s, err_q) in enumerate(
                zip(sample_s, result.absolute_error, strict=True)
            ):
                val = value_in(err_q, "LSB")
                if math.isfinite(val):
                    label = "sample" if len(sample_s) == 1 else f"sample {i}"
                    p1_markers.append(
                        shown.marker(after_s, val, label, "absolute_error", key=str(i))
                    )
        p1_anchors = [
            *([band_lsb] if band_lsb is not None else []),
            *(m.y for m in p1_markers if math.isfinite(m.y) and m.y >= 0.0),
        ]
        p1_base = max(p1_anchors, default=0.0)
        if p1_base > 0.0:
            p1_scale = max(p1_base, float(np.min(m_y)))
            p1_hi = _ERROR_OPEN_FACTOR * p1_scale
            p1_open_y: shown.OpenRange | None = (
                shown.open_range(0.0, p1_hi) if math.isfinite(p1_hi) else None
            )
        else:
            p1_open_y = None

        # Panel 2: reference input departure over the whole window, opening x
        # on its decay window so `bias_kick` and its recovery read clearly.
        departure = np.abs(bias_voltage_v - bias_voltage_v[0])
        bias_kick = value_in(result.bias_kick, "V")
        finite_kick = math.isfinite(bias_kick)
        if finite_kick and bias_kick > 0.0:
            t_kick = float(time[int(np.argmax(departure))])
            above = np.nonzero(departure >= 0.05 * bias_kick)[0]
            tail_t = float(time[int(above[-1])]) if len(above) > 0 else t_kick
            t_kick_hi = min(
                obs_end, max(1.5 * tail_t, t_kick + 5.0 * edge_span, 5.0 * edge_span)
            )
            if t_kick_hi >= 0.85 * obs_end:
                t_kick_hi = obs_end
            t_kick_lo = max(
                t_start,
                min(
                    -edge_span
                    - max(
                        edge_span, 0.05 * max(t_kick_hi - min(0.0, t_kick), edge_span)
                    ),
                    t_kick - edge_span,
                ),
            )
        else:
            t_kick = float(np.clip(0.0, t_start, obs_end))
            t_kick_lo = max(t_start, -2.0 * edge_span)
            t_kick_hi = min(obs_end, 10.0 * edge_span)
        if finite_kick:
            t_kick_lo = min(t_kick_lo, t_kick)
            t_kick_hi = max(t_kick_hi, t_kick)
        if t_kick_lo < t_kick_hi and not (
            t_kick_lo <= t_start and t_kick_hi >= obs_end
        ):
            p2_open_x: shown.OpenRange | None = shown.open_range(t_kick_lo, t_kick_hi)
        else:
            p2_open_x = None
        kx, k_signed = _slice(
            time, bias_voltage_v - bias_voltage_v[0], t_start, obs_end, (t_kick,)
        )
        kx, k_mag = _magnitude(kx, k_signed)
        p2_markers = (
            [shown.marker(t_kick, bias_kick, "bias kick", "bias_kick")]
            if finite_kick
            else []
        )
        if finite_kick:
            fields.append(shown.place("bias_kick", 2, "y"))

        # Panel 3: running driver energy over the whole transient, ending at
        # extract's own `drive_energy`, opening y on 0 to 1.25 times its peak
        # so the curve's shape reads and a distant budget sits at the top edge.
        total_drawn = np.zeros_like(raw_time, dtype=np.float64)
        for current in drawn:
            total_drawn = total_drawn + current
        trapezoids = np.diff(raw_time) * (total_drawn[1:] + total_drawn[:-1]) / 2
        running_energy = supply_v * np.concatenate(([0.0], np.cumsum(trapezoids)))
        energy = value_in(result.drive_energy, "J")
        finite_energy = math.isfinite(energy)
        running_energy[-1] = energy
        p3_markers = (
            [shown.marker(t_end, energy, "drive energy", "drive_energy")]
            if finite_energy
            else []
        )
        if finite_energy:
            fields.append(shown.place("drive_energy", 3, "y"))
        energy_peak = (
            max(float(np.max(running_energy)), energy)
            if finite_energy
            else float(np.max(running_energy))
        )
        energy_hi = _ENERGY_OPEN_FACTOR * energy_peak
        p3_open_y: shown.OpenRange | None = (
            shown.open_range(0.0, energy_hi)
            if math.isfinite(energy_hi)
            and energy_hi > 0.0
            and (not finite_energy or energy >= 0.0)
            else None
        )

        # Panel 4: running residual charge integrated from 0 s through
        # `obs_end` with each sample at its own unclamped abscissa, matching
        # `analysis.integral`'s endpoint clamp so distinct samples keep
        # distinct knots.
        qx, qy = _running_integral(time, differential - target, 0.0, obs_end, sample_s)
        p4_refs = [shown.reference("y", 0.0, "0 C")]
        for after_s in distinct_samples:
            label = (
                "sample"
                if len(distinct_samples) == 1
                else f"sample {sample_s.index(after_s)}"
            )
            p4_refs.append(shown.reference("x", after_s, label))
        p4_markers: list[shown.Marker] = []
        if result.residual_charge:
            fields.append(shown.place("residual_charge", 4, "y"))
            for i, (after_s, q_qty) in enumerate(
                zip(sample_s, result.residual_charge, strict=True)
            ):
                val = value_in(q_qty, "C")
                idx = min(int(np.searchsorted(qx, after_s)), len(qx) - 1)
                if float(qx[idx]) == after_s:
                    qy[idx] = val
                if math.isfinite(val):
                    label = "sample" if len(sample_s) == 1 else f"sample {i}"
                    p4_markers.append(
                        shown.marker(after_s, val, label, "residual_charge", key=str(i))
                    )

        panels = [
            shown.panel(
                x_axis,
                shown.axis("differential error", "LSB"),
                [shown.curve("signed error", s_x, s_y)],
                markers=p0_markers,
                references=p0_refs,
                open_x=p0_open_x,
                open_y=p0_open_y,
            ),
            shown.panel(
                x_axis,
                shown.axis("differential error magnitude", "LSB"),
                [shown.curve("|error|", m_x, m_y)],
                markers=p1_markers,
                references=p1_refs,
                open_y=p1_open_y,
            ),
            shown.panel(
                x_axis,
                shown.axis("reference input departure", "V"),
                [shown.curve(input_net, kx, k_mag)],
                markers=p2_markers,
                open_x=p2_open_x,
            ),
            shown.panel(
                x_axis,
                shown.axis("driver energy", "J"),
                [shown.curve("drive energy", time, running_energy)],
                markers=p3_markers,
                open_y=p3_open_y,
            ),
            shown.panel(
                x_axis,
                shown.axis("residual charge", "C"),
                [shown.curve("residual charge", qx, qy)],
                markers=p4_markers,
                references=p4_refs,
            ),
        ]

        signed_note = " with settling" if p0_markers else ""
        mag_note = " with absolute_error" if p1_markers else ""
        kick_note = ", peaking at bias_kick" if p2_markers else ""
        energy_note = " ending at drive_energy" if p3_markers else ""
        unsettled_clause = (
            " The output did not stay within the band by the end of the "
            "observation window."
            if has_settling and not finite_settling
            else ""
        )
        ref_items = []
        if band_lsb is not None:
            ref_items.append("the settling band")
        if distinct_samples:
            ref_items.append(
                "the sample time" if len(distinct_samples) == 1 else "the sample times"
            )
        if ref_items:
            singular = len(ref_items) == 1 and (
                band_lsb is not None or len(distinct_samples) == 1
            )
            ref_clause = (
                f" A dashed line on the error magnitude panel marks {ref_items[0]}."
                if singular
                else " Dashed lines on the error magnitude panel mark "
                f"{' and '.join(ref_items)}."
            )
        else:
            ref_clause = ""
        caption = (
            f"Code {result.before_code} to {result.after_code} against the "
            "final code's DC operating point, with time from the end of the "
            "last digital edge (0 s). Top to bottom: signed differential "
            f"error{signed_note}; error magnitude{mag_note}; reference "
            f"input departure |Δv({input_net})|{kick_note}; "
            "cumulative driver supply energy over the whole transient"
            f"{energy_note}; and cumulative residual charge integrated from 0 s."
            f"{ref_clause}{unsettled_clause}"
        )
        return shown.figure(panels, caption, fields, shared_x=False)


if __name__ == "__main__":
    program.serve(CodeTransition())
