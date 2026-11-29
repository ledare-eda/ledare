# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""OutputRatios, the mirror bank's own measurement type: a bank of current
mirrors fed its reference current, each output held at one voltage through
an ammeter of its own, at its operating point: each output's current over
the reference current and over its nominal current, its weight times the
reference current, the reference's input voltage, and the current that the
bank takes.

Its fixture feeds the reference current into the input and holds the
outputs, each through a 0 V source on its net, which its parameters name in
the outputs' order, with each one's weight, which the bench reads of the
block's schematic, each transistor's multiplier over the reference's
(decisions/specs.md, "A bench's and a spec's expressions read the block's
source schematic, ..."). It names each output by its ammeter's `n`, the
output's net. One user (proposals/done/measurements.md, "Custom types").
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence

from blocks.mirror_bank.measurements.output_ratios_pb2 import (
    OperatingPoint,
    OutputRatiosParameters,
)
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Op
from ledare.spec.conditions import Condition
from ledare.spec.measurements import program, roles_pb2
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Results,
    RoleError,
    Simulation,
)


def operating_point(
    currents: Mapping[str, float],
    weights: Sequence[tuple[str, float]],
    input_voltage: float,
    reference: float,
) -> OperatingPoint:
    """The bank's operating point from its outputs' `currents`, in amperes
    by output net, in the outputs' order, `input_voltage` in volts and the
    `reference` current in amperes: each output's ratio to the reference,
    and to its nominal current, its weight in `weights`, net and weight in
    the outputs' order, times the reference; and the current that the bank
    takes, the reference's and every output's."""
    return OperatingPoint(
        currents={net: Quantity(value=i, unit="A") for net, i in currents.items()},
        input_voltage=Quantity(value=input_voltage, unit="V"),
        ratios={
            net: Quantity(value=i / reference, unit="A/A")
            for net, i in currents.items()
        },
        normalized_ratios={
            net: Quantity(value=currents[net] / (weight * reference), unit="1")
            for net, weight in weights
        },
        total_current=Quantity(value=reference + sum(currents.values()), unit="A"),
        weights={net: Quantity(value=weight, unit="A/A") for net, weight in weights},
    )


def outputs(
    ammeters: Sequence[roles_pb2.Source],
    weights: Sequence[Quantity],
    fixture: Fixture,
) -> list[tuple[str, str, float]]:
    """Each output, in `ammeters`' order: its net, its ammeter's `n` in
    `fixture`, its ammeter's name, and its weight in `weights`; raises
    RoleError where an ammeter is no source of the fixture or two are on
    one net, and ValueError where the weights aren't one for each ammeter,
    each a whole number of the reference's units."""
    if len(weights) != len(ammeters):
        raise ValueError(
            f"each ammeter's output has a weight: {len(ammeters)} ammeters and "
            f"{len(weights)} weights"
        )
    found: list[tuple[str, str, float]] = []
    for ammeter, quantity in zip(ammeters, weights, strict=True):
        net = fixture.source(ammeter).voltage_source.n
        if any(net == other for other, _, _ in found):
            raise RoleError(
                f"the role ammeters: {ammeter.name} is on {net}, as an earlier "
                "ammeter is, and each output has one"
            )
        weight = value_in(quantity, "1")
        if not (weight > 0 and float(weight).is_integer()):
            raise ValueError(
                f"{net}'s weight is a whole number of the reference's units, "
                f"not {weight:g}"
            )
        found.append((net, ammeter.name, weight))
    return found


class OutputRatios:
    """The bank's operating point, each output's current against the
    reference's and against its weight's, from one operating point."""

    parameters = OutputRatiosParameters
    result = OperatingPoint

    def plan(
        self,
        parameters: OutputRatiosParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        """The operating point; raises RoleError where a role names what
        the fixture lacks, and ValueError for weights that aren't one for
        each ammeter, each a whole number."""
        outputs(parameters.ammeters, parameters.weights, fixture)
        fixture.net(parameters.input)
        return Simulation(analyses=(Op(),))

    def extract(
        self,
        parameters: OutputRatiosParameters,
        fixture: Fixture,
        results: Results,
    ) -> OperatingPoint:
        found = outputs(parameters.ammeters, parameters.weights, fixture)
        (result,) = results.sessions[0]
        return operating_point(
            {net: result.scalar_i(name) for net, name, _ in found},
            [(net, weight) for net, _, weight in found],
            result.scalar_v(fixture.net(parameters.input)),
            value_in(parameters.reference, "A"),
        )


if __name__ == "__main__":
    program.serve(OutputRatios())
