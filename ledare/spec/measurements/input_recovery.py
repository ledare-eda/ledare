"""InputRecovery: how a differential amplifier's outputs recover from a large
input when a small one of the other sign follows it, as a SAR conversion
steps its comparator's inputs, clock period by clock period.

The stimulus is the type's (proposals/done/measurements.md, "The user's
decisions", 1): it drives its fixture's input sources through the inputs'
differences, a period each, equal inputs, then `large`, `-small` for two
periods, `-large`, and `small`, each step taking `edge` at the period's
start, piecewise linear, about each source's DC value in the fixture, the
common mode, each source keeping its AC value; and simulates them in a
transient of a 400th of a period's steps. Half a period into each period
the comparator decides: the recovery is the smaller of the outputs'
difference in the direction of the small input half a period into its
first period and into its last, each after a large input of the other
sign. Of the nodes and the probes that it bounds, it reads each one's least
and greatest voltage over the transient.
"""

from __future__ import annotations

import numpy as np

from ledare import analysis
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Tran
from ledare.spec.conditions import Condition
from ledare.spec.measurements import program
from ledare.spec.measurements.input_recovery_pb2 import (
    InputRecoveryParameters,
    InputRecoveryResult,
)
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Results,
    RoleError,
    Simulation,
    drive,
)
from ledare.spec.measurements.roles_pb2 import Source

# The transient's steps, and its greatest, a period's fraction.
_STEPS_PER_PERIOD = 400


def _differences(parameters: InputRecoveryParameters) -> list[float]:
    """The inputs' difference in each period: equal inputs, then `large`,
    `-small` for two periods, `-large`, and `small`."""
    large = value_in(parameters.large, "V")
    small = value_in(parameters.small, "V")
    return [0.0, large, -small, -small, -large, small]


def _steps(parameters: InputRecoveryParameters) -> list[tuple[float, float]]:
    """The inputs' difference over time, (time, difference) points: each
    period's step at its start, taking `edge`."""
    period = value_in(parameters.period, "s")
    edge = value_in(parameters.edge, "s")
    differences = _differences(parameters)
    times = [0.0]
    levels = [differences[0]]
    for k in range(1, len(differences)):
        times += [k * period, k * period + edge]
        levels += [differences[k - 1], differences[k]]
    return list(zip(times, levels))


def _source(fixture: Fixture, source: Source) -> circuit_pb2.SourceValue:
    """The value of the source that `source` binds in the fixture: its DC
    value, the common mode, about which the type steps it, and its AC
    value, which it keeps."""
    return fixture.source(source).voltage_source.value


def _nodes(parameters: InputRecoveryParameters, fixture: Fixture) -> list[str]:
    """The names by which the result gives the nodes' voltages: each net's,
    and each probe's path inside its instance (`ProbedNet.name`); raises
    RoleError for two of one name, whose voltages one key can't hold."""
    names = [fixture.net(net) for net in parameters.nodes]
    names += [fixture.probe(probe).name for probe in parameters.probes]
    for name in names:
        if names.count(name) > 1:
            raise RoleError(
                f"two nodes of the name {name!r}, which the result gives by their "
                "names: bound one, or each in an instance of its own"
            )
    return names


class InputRecovery:
    """The outputs' difference in the direction of a small input that
    follows a large one of the other sign, half a period into it, and the
    range of each node that it bounds."""

    parameters = InputRecoveryParameters
    result = InputRecoveryResult

    def plan(
        self,
        parameters: InputRecoveryParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        fixture.net(parameters.positive_output)
        fixture.net(parameters.negative_output)
        _nodes(parameters, fixture)
        period = value_in(parameters.period, "s")
        edge = value_in(parameters.edge, "s")
        if not 0 < edge < period:
            raise ValueError(f"steps of {edge:g} s in periods of {period:g} s")
        steps = _steps(parameters)
        positive = _source(fixture, parameters.positive_source)
        negative = _source(fixture, parameters.negative_source)
        drives = (
            drive(
                parameters.positive_source,
                positive.dc,
                ac=positive.ac_magnitude,
                ac_phase_degrees=positive.ac_phase_degrees,
                transient=[(t, positive.dc + d / 2) for t, d in steps],
            ),
            drive(
                parameters.negative_source,
                negative.dc,
                ac=negative.ac_magnitude,
                ac_phase_degrees=negative.ac_phase_degrees,
                transient=[(t, negative.dc - d / 2) for t, d in steps],
            ),
        )
        periods = len(_differences(parameters))
        return Simulation(
            analyses=(
                Tran(
                    period / _STEPS_PER_PERIOD,
                    periods * period,
                    max_step_s=period / _STEPS_PER_PERIOD,
                ),
            ),
            probes=tuple(probe.name for probe in parameters.probes),
            drives=drives,
        )

    def extract(
        self,
        parameters: InputRecoveryParameters,
        fixture: Fixture,
        results: Results,
    ) -> InputRecoveryResult:
        (tran,) = results.sessions[0]
        period = value_in(parameters.period, "s")
        differences = _differences(parameters)
        outputs = np.real(tran.v(fixture.net(parameters.positive_output))) - np.real(
            tran.v(fixture.net(parameters.negative_output))
        )
        found = InputRecoveryResult(
            recovery=Quantity(
                value=min(
                    float(np.sign(differences[k]))
                    * analysis.value_at(tran.x, outputs, (k + 0.5) * period)
                    for k in (2, len(differences) - 1)
                ),
                unit="V",
            )
        )
        _nodes(parameters, fixture)
        voltages = [
            (fixture.net(net), np.real(tran.v(fixture.net(net))))
            for net in parameters.nodes
        ]
        for probe in parameters.probes:
            probed = fixture.probe(probe)
            voltages.append(
                (probed.name, np.real(tran.v(probed.net, inside=probed.inside)))
            )
        for name, values in voltages:
            found.least[name].CopyFrom(Quantity(value=float(np.min(values)), unit="V"))
            found.greatest[name].CopyFrom(
                Quantity(value=float(np.max(values)), unit="V")
            )
        return found


if __name__ == "__main__":
    program.serve(InputRecovery())
