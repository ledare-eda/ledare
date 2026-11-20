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
bench fixes is its fixture's, ..."). It names each output by its ammeter's
`n`, the output's net. One user, the mirror bank's half of what
CurrentSettling would have been (proposals/done/measurements.md, "Custom
types"; decisions/specs.md, "CurrentSettling is no library type: ...").
"""

from __future__ import annotations

import math
from collections.abc import Mapping, Sequence

import numpy as np

from blocks.mirror_bank.measurements import output_step_pb2
from blocks.mirror_bank.measurements.output_step_pb2 import (
    OutputResponse,
    OutputStepParameters,
)
from ledare import analysis
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Tran
from ledare.spec.conditions import Condition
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
        """The step's transient, its stepped ammeter driven from the held
        level less the voltage before to the held level less the voltage
        after; raises RoleError where a role names what the fixture lacks,
        and ValueError for a voltage that isn't finite or a time that isn't
        finite and positive."""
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
        return Simulation(
            analyses=(
                Tran(min(rise_s / 50, maximum), end + observe_s, max_step_s=maximum),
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
        ammeters = _stepped(parameters, fixture)
        output = fixture.source(parameters.stepped).voltage_source.n
        result = results.sessions[0][0]
        return step_response(
            output,
            result.x - ramp_end(value_in(parameters.rise, "s")),
            np.real(result.v(output)),
            np.real(result.v(fixture.net(parameters.input))),
            {net: np.real(result.i(name)) for net, name in ammeters.items()},
            tuple(value_in(sample, "s") for sample in parameters.samples),
            tuple(value_in(fraction, "1") for fraction in parameters.fractions),
        )


if __name__ == "__main__":
    program.serve(OutputStep())
