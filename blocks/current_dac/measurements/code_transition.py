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
"CurrentSettling is no library type, ...").
"""

from __future__ import annotations

import math
from collections.abc import Sequence

import numpy as np

from blocks.current_dac.measurements import code_transition_pb2
from blocks.current_dac.measurements.code_transfer import (
    check_code,
    codes,
    driven,
    high,
    levels,
)
from blocks.current_dac.measurements.code_transition_pb2 import CodeTransitionParameters
from ledare import analysis
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Op, Tran
from ledare.spec.conditions import Condition
from ledare.spec.measurements import program
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Results,
    Simulation,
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


class CodeTransition:
    """An update's transient, its controls driven from code to code, and
    the final code's operating point, read as one transition."""

    parameters = CodeTransitionParameters
    result = code_transition_pb2.CodeTransition

    def plan(
        self,
        parameters: CodeTransitionParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> tuple[Simulation, Simulation]:
        """The update's transient, from the start through the observation
        after the later edges, and the final code's operating point; raises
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
            ),
            Simulation(
                analyses=(Op(),),
                drives=driven(parameters.controls, parameters.after, level),
            ),
        )

    def extract(
        self,
        parameters: CodeTransitionParameters,
        fixture: Fixture,
        results: Results,
    ) -> code_transition_pb2.CodeTransition:
        rise_s = value_in(parameters.rise, "s")
        skew_s = _seconds(parameters.skew, parameters, "skew")
        _, end = edges(rise_s, skew_s)
        (result,) = results.sessions[0]
        (final,) = results.sessions[1]
        target = final.scalar_i(parameters.outp.name) - final.scalar_i(
            parameters.outn.name
        )
        # A rail driver takes charge from its supply on a rising edge, and
        # dumps discharge to ground rather than recovering it. Net signed
        # charge, or an ideal source's PWL voltage times current, would
        # credit that discharge against the driver's actual supply cost.
        drivers = [parameters.supply.name, *(c.name for c in parameters.controls)]
        charge = sum(
            analysis.integral(
                result.x,
                np.maximum(-np.real(result.i(source)), 0.0),
                float(result.x[0]),
                float(result.x[-1]),
            )
            for source in drivers
        )
        return code_transition(
            parameters.before,
            parameters.after,
            result.x - end,
            np.real(result.i(parameters.outp.name)).astype(np.float64),
            np.real(result.i(parameters.outn.name)).astype(np.float64),
            np.real(result.v(fixture.net(parameters.input))).astype(np.float64),
            target,
            value_in(parameters.reference, "A"),
            high(fixture, parameters.supply) * charge,
            tuple(value_in(sample, "s") for sample in parameters.samples),
            value_in(parameters.band, "LSB") if parameters.HasField("band") else None,
        )


if __name__ == "__main__":
    program.serve(CodeTransition())
