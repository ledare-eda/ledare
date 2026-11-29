# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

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
and greatest voltage over the transient. It shows the driven input
difference, the output difference times the sign of each half's small step
with both readings and `recovery`, opening on zero and both readings, and,
where nodes or probes are bounded, each one's voltage with its least and
greatest (`InputRecovery.show`).
"""

from __future__ import annotations

import math
from typing import NamedTuple

import numpy as np
import numpy.typing as npt

from ledare import analysis
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Tran
from ledare.spec.conditions import Condition
from ledare.spec.measurements import figure as shown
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


class _Reading(NamedTuple):
    """What `extract` and `show` read from the transient: its time in seconds,
    the outputs' difference in volts, the two small-input readings (each its
    time, sign and signed output difference), and each bounded node's or
    probe's voltage waveform."""

    time: npt.NDArray[np.float64]
    outputs: npt.NDArray[np.float64]
    readings: tuple[tuple[float, float, float], tuple[float, float, float]]
    voltages: list[tuple[str, npt.NDArray[np.float64]]]


def _read(
    parameters: InputRecoveryParameters, fixture: Fixture, results: Results
) -> _Reading:
    """Reads the transient once for both `extract` and `show`."""
    (tran,) = results.sessions[0]
    period = value_in(parameters.period, "s")
    differences = _differences(parameters)
    outputs = np.real(tran.v(fixture.net(parameters.positive_output))) - np.real(
        tran.v(fixture.net(parameters.negative_output))
    )
    first_at = (2 + 0.5) * period
    last_at = (len(differences) - 1 + 0.5) * period
    first_sign = float(np.sign(differences[2]))
    last_sign = float(np.sign(differences[len(differences) - 1]))
    first_value = first_sign * analysis.value_at(tran.x, outputs, first_at)
    last_value = last_sign * analysis.value_at(tran.x, outputs, last_at)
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
    return _Reading(
        time=tran.x,
        outputs=outputs,
        readings=(
            (first_at, first_sign, first_value),
            (last_at, last_sign, last_value),
        ),
        voltages=voltages,
    )


def _driven_input(
    parameters: InputRecoveryParameters, fixture: Fixture, end_time: float
) -> tuple[list[float], list[float]]:
    """The inputs' difference as `plan` drives it, extended to `end_time`."""
    steps = _steps(parameters)
    offset = (
        _source(fixture, parameters.positive_source).dc
        - _source(fixture, parameters.negative_source).dc
    )
    times = [t for t, _ in steps]
    values = [offset + d for _, d in steps]
    if end_time > times[-1]:
        times.append(end_time)
        values.append(values[-1])
    return times, values


def _signed_output(
    time: npt.NDArray[np.float64],
    outputs: npt.NDArray[np.float64],
    period: float,
    first_sign: float,
    last_sign: float,
) -> tuple[npt.NDArray[np.float64], npt.NDArray[np.float64]]:
    """The outputs' difference scaled by `first_sign` up to 4 periods and by
    `last_sign` from 4 periods on, parted by a NaN gap where the sign flips."""
    if first_sign == last_sign:
        return time, first_sign * outputs
    split = 4.0 * period
    at_split = analysis.value_at(time, outputs, split)
    before = time < split
    after = time > split
    t_parts: list[npt.NDArray[np.float64]] = []
    y_parts: list[npt.NDArray[np.float64]] = []
    in_range = float(time[0]) <= split <= float(time[-1])
    if np.any(before) or np.any(time == split):
        t_parts.append(time[before])
        y_parts.append(first_sign * outputs[before])
        if in_range:
            t_parts.append(np.array([split], dtype=np.float64))
            y_parts.append(np.array([first_sign * at_split], dtype=np.float64))
    if np.any(after) or np.any(time == split):
        if t_parts:
            t_parts.append(np.array([math.nan], dtype=np.float64))
            y_parts.append(np.array([math.nan], dtype=np.float64))
        if in_range:
            t_parts.append(np.array([split], dtype=np.float64))
            y_parts.append(np.array([last_sign * at_split], dtype=np.float64))
        t_parts.append(time[after])
        y_parts.append(last_sign * outputs[after])
    if not t_parts:
        return time, first_sign * outputs
    return np.concatenate(t_parts), np.concatenate(y_parts)


def _output_open_y(
    first_value: float, last_value: float, recovery: float, small: float
) -> shown.OpenRange | None:
    """Opening y range for the oriented output panel: frames `0 V` and both
    small-input readings with half their span on each side so the reading
    against its limit reads at a glance without cropping the large-input
    excursions; when both readings are zero, frames `0 V` and `|small|`
    instead so the opening stays near the small-input scale, and with
    `small` zero too, `open_around`'s own range about zero. None where a
    reading is not finite."""
    if not (
        math.isfinite(first_value)
        and math.isfinite(last_value)
        and math.isfinite(recovery)
    ):
        return None
    anchors = [0.0, first_value, last_value, recovery]
    if min(anchors) == max(anchors) and small != 0.0 and math.isfinite(small):
        anchors.append(abs(small))
    return shown.open_around(anchors, margin=0.5)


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
        reading = _read(parameters, fixture, results)
        (_, _, first_value), (_, _, last_value) = reading.readings
        found = InputRecoveryResult(
            recovery=Quantity(value=min(first_value, last_value), unit="V")
        )
        for name, values in reading.voltages:
            found.least[name].CopyFrom(Quantity(value=float(np.min(values)), unit="V"))
            found.greatest[name].CopyFrom(
                Quantity(value=float(np.max(values)), unit="V")
            )
        return found

    def show(
        self,
        parameters: InputRecoveryParameters,
        fixture: Fixture,
        results: Results,
        result: InputRecoveryResult,
    ) -> shown.Figure:
        """The driven input difference, the output difference oriented in
        each small input's direction with both readings and `recovery`
        (opening on zero and both readings), and, when nodes or probes are
        bounded, each one's voltage with its `least` and `greatest`."""
        reading = _read(parameters, fixture, results)
        period = value_in(parameters.period, "s")
        (first_at, first_sign, first_value), (last_at, last_sign, last_value) = (
            reading.readings
        )
        x = shown.axis("time", "s")
        in_t, in_v = _driven_input(parameters, fixture, float(reading.time[-1]))
        signed_t, signed_y = _signed_output(
            reading.time, reading.outputs, period, first_sign, last_sign
        )
        worst = 1 if last_value < first_value else 0
        recovery_v = value_in(result.recovery, "V")
        small_v = value_in(parameters.small, "V")
        # Place the judged `recovery` marker first so its label gets priority
        # over the other reading's longer unplaced label on narrow panels.
        if worst == 0:
            output_markers = [
                shown.marker(first_at, recovery_v, "recovery", "recovery"),
                shown.marker(last_at, last_value, "last"),
            ]
        else:
            output_markers = [
                shown.marker(last_at, recovery_v, "recovery", "recovery"),
                shown.marker(first_at, first_value, "first"),
            ]
        panels: list[shown.Panel] = [
            shown.panel(
                x,
                shown.axis("input difference", "V"),
                [shown.curve("input difference", in_t, in_v)],
                references=[shown.reference("y", 0.0, "0 V")],
            ),
            shown.panel(
                x,
                shown.axis("output in small input's direction", "V"),
                [shown.curve("output difference", signed_t, signed_y)],
                markers=output_markers,
                references=[shown.reference("y", 0.0, "0 V")],
                open_y=_output_open_y(first_value, last_value, recovery_v, small_v),
            ),
        ]
        fields: list[shown.FieldPlace] = [shown.place("recovery", 1, "y")]
        caption = (
            "The output difference is drawn times the sign of the small "
            "step of its half of the transient, the first's until 4 periods "
            "and the last's after, and recovery is the smaller reading half "
            "a period into the first and last small inputs."
        )
        if reading.voltages:
            node_curves: list[shown.Curve] = []
            node_markers: list[shown.Marker] = []
            for name, values in reading.voltages:
                node_curves.append(
                    shown.curve(
                        name,
                        reading.time,
                        values,
                        collection=("least", "greatest"),
                        key=name,
                    )
                )
                min_at = int(np.argmin(values))
                max_at = int(np.argmax(values))
                node_markers.append(
                    shown.marker(
                        float(reading.time[min_at]),
                        value_in(result.least[name], "V"),
                        f"{name} least",
                        "least",
                        key=name,
                    )
                )
                node_markers.append(
                    shown.marker(
                        float(reading.time[max_at]),
                        value_in(result.greatest[name], "V"),
                        f"{name} greatest",
                        "greatest",
                        key=name,
                    )
                )
            panels.append(
                shown.panel(
                    x,
                    shown.axis("node voltage", "V"),
                    node_curves,
                    markers=node_markers,
                )
            )
            fields.extend(
                [shown.place("least", 2, "y"), shown.place("greatest", 2, "y")]
            )
            caption = (
                "The output difference is drawn times the sign of the small "
                "step of its half of the transient, the first's until 4 "
                "periods and the last's after, and recovery is the smaller "
                "reading half a period into the first and last small "
                "inputs; the bottom panel shows each bounded node's voltage "
                "with its least and greatest over the transient."
            )
        return shown.figure(panels, caption, fields, shared_x=True)


if __name__ == "__main__":
    program.serve(InputRecovery())
