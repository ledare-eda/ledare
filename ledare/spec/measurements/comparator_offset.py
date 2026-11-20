"""ComparatorOffset: a clocked comparator's input-referred offset from a
scan of its decisions, `steps` cycles whose sources' differences rise
evenly from `span` below 0 to `span` above it: the middle between the
inputs' differences at the clock's edge of the last cycle that decides
negative and the first after it that decides positive, to within the
scan's step (comparator.py, which states its fixture, its stimulus and its
reading).

The scan is the type's stimulus, which it drives its fixture's input
sources with.
"""

from __future__ import annotations

import numpy as np

from ledare.quantity.quantity import Quantity, value_in
from ledare.spec.conditions import Condition
from ledare.spec.measurements import comparator, program
from ledare.spec.measurements.comparator_offset_pb2 import (
    ComparatorOffsetParameters,
    ComparatorOffsetResult,
)
from ledare.spec.measurements.measurement_type import Fixture, Results, Simulation


def _reading(
    parameters: ComparatorOffsetParameters, fixture: Fixture
) -> comparator.Reading:
    comparator.check_reading(
        fixture,
        (
            parameters.positive_source,
            parameters.negative_source,
            parameters.positive_input,
            parameters.negative_input,
            parameters.positive_output,
            parameters.negative_output,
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


def _scan(parameters: ComparatorOffsetParameters) -> list[float]:
    """The scan's differences; raises ValueError for one that can't find a
    change of sign."""
    span = value_in(parameters.span, "V")
    if not (np.isfinite(span) and span > 0 and parameters.steps >= 2):
        raise ValueError(
            f"a scan of {parameters.steps} cycles from -{span:g} V to {span:g} V, "
            "where a change of sign needs two or more either side of 0"
        )
    return [float(d) for d in np.linspace(-span, span, parameters.steps)]


class ComparatorOffset:
    """A clocked comparator's offset from its decisions' change of sign."""

    parameters = ComparatorOffsetParameters
    result = ComparatorOffsetResult

    def plan(
        self,
        parameters: ComparatorOffsetParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Simulation:
        reading = _reading(parameters, fixture)
        differences = _scan(parameters)
        return Simulation(
            analyses=(comparator.transient(reading.timing, len(differences)),),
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
        parameters: ComparatorOffsetParameters,
        fixture: Fixture,
        results: Results,
    ) -> ComparatorOffsetResult:
        (result,) = results.sessions[0]
        reading = _reading(parameters, fixture)
        count = len(_scan(parameters))
        found = comparator.offset(
            comparator.decisions(result, fixture, reading, count),
            comparator.inputs_at_edges(
                result, fixture, reading, reading.timing.rising(count)
            ),
            value_in(parameters.span, "V"),
        )
        return ComparatorOffsetResult(offset=Quantity(value=found, unit="V"))


if __name__ == "__main__":
    program.serve(ComparatorOffset())
