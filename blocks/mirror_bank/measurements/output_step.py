# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""OutputStep, the mirror bank's own measurement type: a bank of current
mirrors fed its reference current, every output held at one voltage, one
output's voltage ramped either way: the other outputs' current errors and
settling against their currents before the ramp, and the reference input's
kick.

Its fixture holds the outputs, each through a 0 V source on its net, by one
source of their level. The ramp is the type's: it drives the stepped
output's ammeter so that its output stands at the step's voltage before,
for twenty ramp times, and ramps to the voltage after, the held level less
each, so that the drive and the reading can't disagree on when the ramp
ends (decisions/specs.md, "A source's waveform in a transient that its
bench fixes is its fixture's, ..."). Its transient integrates with Gear
unless `trapezoidal` is set, which a spec leaves unset and a test or a
script uses to compare methods. It names each output by its ammeter's
`n`, the output's net. One user, the mirror bank's half of what
CurrentSettling would have been (proposals/done/measurements.md, "Custom
types"; decisions/specs.md, "CurrentSettling is no library type: ..."). It
shows the stepped output's voltage, the other outputs' fractional current
error magnitudes, the stepped output's own current error, and the reference
input's departure from its initial voltage (`OutputStep.show`).
"""

from __future__ import annotations

import math
from collections.abc import Mapping, Sequence

import numpy as np
import numpy.typing as npt

from blocks.mirror_bank.measurements import output_step_pb2
from blocks.mirror_bank.measurements.output_step_pb2 import (
    OutputResponse,
    OutputStepParameters,
)
from ledare import analysis
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Tran
from ledare.spec.conditions import Condition
from ledare.spec.measurements import figure as shown
from ledare.spec.measurements import program
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Results,
    RoleError,
    Simulation,
    drive,
)


def ramp_end(rise_s: float) -> float:
    """When an output step's ramp ends, in seconds: the initial operating
    point is held for twenty ramp times, then the ramp takes `rise_s`."""
    start = 20 * rise_s
    return start + rise_s


def step_response(
    output: str,
    time: np.ndarray,
    voltage: np.ndarray,
    bias_voltage: np.ndarray,
    currents: Mapping[str, np.ndarray],
    sample_s: Sequence[float] = (),
    fractions: Sequence[float] = (),
) -> output_step_pb2.OutputStep:
    """The bank's response to a ramp on `output`, from its waveforms:
    `time` in seconds from the ramp's end, the stepped output's `voltage`,
    ibias's `bias_voltage` and each output's current by its net, positive
    into the bank. Each output's error at each of `sample_s`, which must
    be in the observation window, and its settling within each of
    `fractions` of its initial current, which must be finite and
    positive. An output whose initial current is 0 or not finite, whose
    fractional error is undefined, keeps its current but has none of
    these figures, and the others keep theirs."""
    last = float(time[-1])
    for after_s in sample_s:
        # Subtracting the ramp's end from the simulator's stop time can
        # round the observation window's endpoint by a few ulps.
        if not 0 <= after_s or (
            after_s > last and not math.isclose(after_s, last, rel_tol=1e-12)
        ):
            raise ValueError("after_s must be within the observation window")
    for fraction in fractions:
        if not math.isfinite(fraction) or fraction <= 0:
            raise ValueError("fraction must be finite and positive")
    responses: dict[str, OutputResponse] = {}
    for net, current in currents.items():
        response = OutputResponse(current=current)
        initial = float(current[0])
        if math.isfinite(initial) and initial != 0:
            for after_s in sample_s:
                error = analysis.value_at(time, current, after_s) / initial - 1
                response.error.add(value=error, unit="1")
                response.absolute_error.add(value=abs(error), unit="1")
            for fraction in fractions:
                response.settling.add(
                    value=analysis.settling_time(
                        time, current, initial, abs(initial) * fraction
                    ),
                    unit="s",
                )
        responses[net] = response
    return output_step_pb2.OutputStep(
        output=output,
        time=time,
        voltage=voltage,
        bias_voltage=bias_voltage,
        bias_kick=Quantity(
            value=float(np.max(np.abs(bias_voltage - bias_voltage[0]))), unit="V"
        ),
        outputs=responses,
    )


def longest_step(rise_s: float, observe_s: float, max_step_s: float | None) -> float:
    """The longest internal step of a step's transient: a tenth of the
    ramp or a thousandth of the observation window, or `max_step_s` where
    it is less."""
    maximum = min(rise_s / 10, observe_s / 1000)
    if max_step_s is not None:
        maximum = min(maximum, max_step_s)
    return maximum


def check_times(
    before_v: float,
    after_v: float,
    held_v: float,
    rise_s: float,
    observe_s: float,
    max_step_s: float | None,
) -> None:
    """Raises ValueError where a voltage of a step isn't finite, or a time
    isn't finite and positive."""
    if not all(math.isfinite(v) for v in (before_v, after_v, held_v)):
        raise ValueError("output voltages must be finite")
    if not all(math.isfinite(t) and t > 0 for t in (rise_s, observe_s)):
        raise ValueError("rise_s and observe_s must be finite and positive")
    if max_step_s is not None and (not math.isfinite(max_step_s) or max_step_s <= 0):
        raise ValueError("max_step_s must be finite and positive")


def _max_step(parameters: OutputStepParameters) -> float | None:
    """The longest step that `parameters` state, in seconds, or None."""
    if not parameters.HasField("max_step"):
        return None
    return value_in(parameters.max_step, "s")


def _stepped(parameters: OutputStepParameters, fixture: Fixture) -> dict[str, str]:
    """Each output's ammeter by its net, `n` in `fixture`, in the
    ammeters' order; raises RoleError where an ammeter is no source of the
    fixture, two are on one net, or the stepped one is none of them."""
    found: dict[str, str] = {}
    for ammeter in parameters.ammeters:
        net = fixture.source(ammeter).voltage_source.n
        if net in found:
            raise RoleError(
                f"the role ammeters: {ammeter.name} is on {net}, as an earlier "
                "ammeter is, and each output has one"
            )
        found[net] = ammeter.name
    if parameters.stepped.name not in found.values():
        raise RoleError(
            f"the role stepped: {parameters.stepped.name} is none of the outputs' "
            f"ammeters, {', '.join(found.values())}"
        )
    return found


def _waveforms(
    parameters: OutputStepParameters,
    fixture: Fixture,
    results: Results,
) -> tuple[
    dict[str, str],
    str,
    npt.NDArray[np.float64],
    npt.NDArray[np.float64],
    npt.NDArray[np.float64],
    dict[str, npt.NDArray[np.float64]],
    tuple[float, ...],
    tuple[float, ...],
]:
    """The step's ammeters, stepped net, waveforms shifted to the ramp's
    end, sample times and settling fractions, shared by `extract` and
    `show`."""
    ammeters = _stepped(parameters, fixture)
    output = fixture.source(parameters.stepped).voltage_source.n
    result = results.sessions[0][0]
    return (
        ammeters,
        output,
        result.x - ramp_end(value_in(parameters.rise, "s")),
        np.real(result.v(output)),
        np.real(result.v(fixture.net(parameters.input))),
        {net: np.real(result.i(name)) for net, name in ammeters.items()},
        tuple(value_in(sample, "s") for sample in parameters.samples),
        tuple(value_in(fraction, "1") for fraction in parameters.fractions),
    )


def _has_initial(current: npt.NDArray[np.float64]) -> bool:
    """Whether `current` starts at a finite nonzero current, so its
    fractional error is defined."""
    initial = float(current[0])
    return math.isfinite(initial) and initial != 0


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


# Opening y ceiling for a `|current error|` panel: 2.5 times the largest
# settling band or marker ordinate so the bands, sample reading and a limit
# of that order read while ramp spikes stay a "show all" away.
_ERROR_OPEN_FACTOR = 2.5


def _error_open_y(
    fractions: Sequence[float],
    markers: Sequence[shown.Marker],
) -> shown.OpenRange | None:
    """Opening y range `[0, 2.5 * scale]` in percent for a `|current error|`
    panel, where `scale` is the largest finite positive settling band (in %)
    or finite nonnegative marker ordinate; None where there is no positive
    anchor or the ceiling is not finite. Every error curve starts at 0 %
    before the ramp, so `[0, 2.5 * scale]` always intersects the data."""
    anchors = [
        *(frac * 100.0 for frac in fractions if math.isfinite(frac) and frac > 0.0),
        *(m.y for m in markers if math.isfinite(m.y) and m.y >= 0.0),
    ]
    scale = max(anchors, default=0.0)
    if scale <= 0.0:
        return None
    hi = _ERROR_OPEN_FACTOR * scale
    if not math.isfinite(hi):
        return None
    return shown.open_range(0.0, hi)


class OutputStep:
    """One output's voltage ramped, its ammeter driven, the others held,
    read as each output's response against its current before the ramp."""

    parameters = OutputStepParameters
    result = output_step_pb2.OutputStep

    def plan(
        self,
        parameters: OutputStepParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        """The step's transient, integrated by Gear unless `trapezoidal`
        is set (for a test or a script that compares methods; a spec leaves
        it unset), its stepped ammeter driven from the held level less the
        voltage before to the held level less the voltage after; raises
        RoleError where a role names what the fixture lacks, and ValueError
        for a voltage that isn't finite or a time that isn't finite and
        positive."""
        _stepped(parameters, fixture)
        fixture.net(parameters.input)
        held_v = fixture.source(parameters.held).voltage_source.value.dc
        before_v = value_in(parameters.before, "V")
        after_v = value_in(parameters.after, "V")
        rise_s = value_in(parameters.rise, "s")
        observe_s = value_in(parameters.observe, "s")
        max_step_s = _max_step(parameters)
        check_times(before_v, after_v, held_v, rise_s, observe_s, max_step_s)
        start = 20 * rise_s
        end = ramp_end(rise_s)
        maximum = longest_step(rise_s, observe_s, max_step_s)
        method = "trapezoidal" if parameters.trapezoidal else "gear"
        return Simulation(
            analyses=(
                Tran(
                    min(rise_s / 50, maximum),
                    end + observe_s,
                    max_step_s=maximum,
                    method=method,
                ),
            ),
            drives=(
                drive(
                    parameters.stepped,
                    held_v - before_v,
                    transient=[
                        (0.0, held_v - before_v),
                        (start, held_v - before_v),
                        (end, held_v - after_v),
                    ],
                ),
            ),
        )

    def extract(
        self,
        parameters: OutputStepParameters,
        fixture: Fixture,
        results: Results,
    ) -> output_step_pb2.OutputStep:
        _, output, time, voltage, bias_voltage, currents, sample_s, fractions = (
            _waveforms(parameters, fixture, results)
        )
        return step_response(
            output,
            time,
            voltage,
            bias_voltage,
            currents,
            sample_s,
            fractions,
        )

    def show(
        self,
        parameters: OutputStepParameters,
        fixture: Fixture,
        results: Results,
        result: output_step_pb2.OutputStep,
    ) -> shown.Figure:
        """The stepped output's voltage, the other outputs' fractional
        current error magnitudes (placing `outputs.absolute_error[i]` on y
        and `outputs.settling[j]` on x, opening y on 0 to 2.5 times the
        largest settling band or marker ordinate when positive, else whole),
        the stepped output's own current error (taking that role and opening
        y range when no other output has a defined error), and the reference
        input's departure from its initial voltage with `bias_kick` placed on
        y, sharing the full transient time from the ramp's end."""
        ammeters, output, time, voltage, bias_voltage, currents, sample_s, fractions = (
            _waveforms(parameters, fixture, results)
        )
        input_net = fixture.net(parameters.input)
        t_start, t_end = float(time[0]), float(time[-1])
        t_hi = max([t_end, *sample_s])
        vx, vy = (
            (time, voltage) if t_hi == t_end else _slice(time, voltage, t_start, t_hi)
        )

        departure = np.abs(bias_voltage - bias_voltage[0])
        bias_kick = value_in(result.bias_kick, "V")
        finite_kick = math.isfinite(bias_kick)
        if finite_kick and bias_kick > 0.0:
            t_kick = float(time[int(np.argmax(departure))])
        else:
            t_kick = float(np.clip(0.0, t_start, t_hi))

        other_defined = [
            net for net in ammeters if net != output and _has_initial(currents[net])
        ]
        stepped_defined = _has_initial(currents[output])
        undefined_nets = [net for net in ammeters if not _has_initial(currents[net])]

        x_axis = shown.axis("time from ramp end", "s")
        v_refs = [shown.reference("x", 0.0, "ramp end")] if t_start < 0.0 < t_hi else []
        panels: list[shown.Panel] = [
            shown.panel(
                x_axis,
                shown.axis(f"stepped voltage ({output})", "V"),
                [shown.curve(output, vx, vy)],
                references=v_refs,
            )
        ]
        fields: list[shown.FieldPlace] = []
        unsettled_bands: list[str] = []
        distinct_samples = tuple(dict.fromkeys(sample_s))

        def _error_markers_refs_and_places(
            nets: Sequence[str], panel_index: int
        ) -> tuple[list[shown.Marker], list[shown.Reference]]:
            markers: list[shown.Marker] = []
            for i, after_s in enumerate(sample_s):
                fields.append(
                    shown.place(f"outputs.absolute_error[{i}]", panel_index, "y")
                )
                for net in nets:
                    abs_pct = value_in(result.outputs[net].absolute_error[i], "%")
                    if math.isfinite(abs_pct):
                        label = net if len(sample_s) == 1 else f"{net} #{i + 1}"
                        markers.append(
                            shown.marker(
                                after_s,
                                abs_pct,
                                label,
                                f"outputs.absolute_error[{i}]",
                                key=net,
                            )
                        )
            for j, frac in enumerate(fractions):
                fields.append(shown.place(f"outputs.settling[{j}]", panel_index, "x"))
                pct = f"{frac * 100:g}%"
                any_finite = False
                for net in nets:
                    st = value_in(result.outputs[net].settling[j], "s")
                    if math.isfinite(st):
                        any_finite = True
                        initial = float(currents[net][0])
                        abs_err_pct = (
                            abs(
                                analysis.value_at(time, currents[net], st) / initial
                                - 1.0
                            )
                            * 100.0
                        )
                        markers.append(
                            shown.marker(
                                st,
                                abs_err_pct,
                                f"{net} {pct}",
                                f"outputs.settling[{j}]",
                                key=net,
                            )
                        )
                if not any_finite:
                    unsettled_bands.append(pct)
            refs: list[shown.Reference] = []
            # Emit settling-band references in ascending order so the lowest
            # band claims the right-side space above its line first.
            for frac in sorted(fractions):
                pct = f"{frac * 100:g}%"
                refs.append(shown.reference("y", frac * 100.0, pct))
            # Emit one unlabelled dashed vertical for every distinct sample
            # time, including at the window's end.
            for after_s in distinct_samples:
                refs.append(shown.reference("x", after_s, ""))
            return markers, refs

        if other_defined:
            other_panel = len(panels)
            other_curves: list[shown.Curve] = []
            for net in other_defined:
                initial = float(currents[net][0])
                err_pct = (currents[net] / initial - 1.0) * 100.0
                extra = [
                    *sample_s,
                    *(
                        value_in(q, "s")
                        for q in result.outputs[net].settling
                        if math.isfinite(value_in(q, "s"))
                    ),
                ]
                cx, cy = _slice(time, err_pct, t_start, t_hi, extra)
                cx, mag = _magnitude(cx, cy)
                other_curves.append(
                    shown.curve(net, cx, mag, collection="outputs", key=net)
                )
            other_markers, other_refs = _error_markers_refs_and_places(
                other_defined, other_panel
            )
            panels.append(
                shown.panel(
                    x_axis,
                    shown.axis("other outputs, |current error|", "%"),
                    other_curves,
                    markers=other_markers,
                    references=other_refs,
                    open_y=_error_open_y(fractions, other_markers),
                )
            )

        if stepped_defined:
            step_panel = len(panels)
            initial = float(currents[output][0])
            step_err_pct = (currents[output] / initial - 1.0) * 100.0
            step_extra = (
                [
                    *sample_s,
                    *(
                        value_in(q, "s")
                        for q in result.outputs[output].settling
                        if math.isfinite(value_in(q, "s"))
                    ),
                ]
                if not other_defined
                else []
            )
            sx, sy = _slice(time, step_err_pct, t_start, t_hi, step_extra)
            if other_defined:
                step_markers: list[shown.Marker] = []
                step_refs = [shown.reference("y", 0.0, "0%")]
                step_curve = shown.curve(output, sx, sy)
                step_y_label = f"stepped output ({output}), current error"
                step_open_y: shown.OpenRange | None = None
            else:
                sx, smag = _magnitude(sx, sy)
                step_markers, step_refs = _error_markers_refs_and_places(
                    [output], step_panel
                )
                step_curve = shown.curve(
                    output, sx, smag, collection="outputs", key=output
                )
                step_y_label = f"stepped output ({output}), |current error|"
                step_open_y = _error_open_y(fractions, step_markers)
            panels.append(
                shown.panel(
                    x_axis,
                    shown.axis(step_y_label, "%"),
                    [step_curve],
                    markers=step_markers,
                    references=step_refs,
                    open_y=step_open_y,
                )
            )

        bias_panel = len(panels)
        bx, b_signed = _slice(
            time, bias_voltage - bias_voltage[0], t_start, t_hi, (t_kick,)
        )
        bx, b_mag = _magnitude(bx, b_signed)
        bias_markers = (
            [shown.marker(t_kick, bias_kick, "bias kick", "bias_kick")]
            if finite_kick
            else []
        )
        if finite_kick:
            fields.append(shown.place("bias_kick", bias_panel, "y"))
        panels.append(
            shown.panel(
                x_axis,
                shown.axis("reference input departure", "V"),
                [shown.curve(input_net, bx, b_mag)],
                markers=bias_markers,
            )
        )

        parts = [
            f"Time runs from the end of the ramp on {output} (0 s).",
            f"Top to bottom: {output} voltage;",
        ]
        if other_defined:
            parts.append(
                "the other outputs' fractional current error magnitude from "
                "before the ramp;"
            )
        if stepped_defined:
            step_kind = (
                "fractional current error on its own scale"
                if other_defined
                else "fractional current error magnitude"
            )
            parts.append(f"{output}'s own {step_kind};")
        kick_note = ", peaking at bias_kick" if finite_kick else ""
        parts.append(
            f"and the reference input's departure |Δv({input_net})| from its "
            f"initial voltage{kick_note}."
        )
        if (other_defined or stepped_defined) and distinct_samples:
            parts.append(
                "A dashed vertical line marks the sample time."
                if len(distinct_samples) == 1
                else "Dashed vertical lines mark the sample times."
            )
        if unsettled_bands:
            joined = ", ".join(unsettled_bands)
            parts.append(
                f"No focused output stayed within {joined} by the end of the "
                "observation window."
            )
        if undefined_nets:
            names = ", ".join(undefined_nets)
            reason = (
                "its initial current is"
                if len(undefined_nets) == 1
                else "their initial currents are"
            )
            parts.append(
                f"Fractional error is omitted for {names} because {reason} "
                "zero or not finite."
            )
        caption = " ".join(parts)
        return shown.figure(panels, caption, fields, shared_x=True)


if __name__ == "__main__":
    program.serve(OutputStep())
