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
"""

from __future__ import annotations

from ledare.quantity.quantity import Quantity, value_in
from ledare.spec.conditions import Condition
from ledare.spec.measurements import comparator, program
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
        (result,) = results.sessions[0]
        found = comparator.cycles(
            result,
            fixture,
            _reading(parameters, fixture),
            [value_in(d, "V") for d in parameters.differences],
            supply=parameters.supply,
            clocks=(parameters.clock, *parameters.other_clocks),
            precharged=parameters.precharged,
            commit_fraction=_commit_fraction(parameters),
        )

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


if __name__ == "__main__":
    program.serve(ComparatorCycles())
