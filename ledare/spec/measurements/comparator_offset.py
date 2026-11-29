# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""ComparatorOffset: a clocked comparator's input-referred offset from a
scan of its decisions, `steps` cycles whose sources' differences rise
evenly from `span` below 0 to `span` above it: the midpoint of the first
transition from a negative decision to a positive one, to within the
scan's step (comparator.py, which states its fixture, its stimulus and its
reading).

The scan is the type's stimulus, which it drives its fixture's input
sources with. It shows the scan's signed outputs' difference at each
evaluation's end against its inputs' difference at the clock's rising edge
(`ComparatorOffset.show`).
"""

from __future__ import annotations

import math

import numpy as np

from ledare.quantity.quantity import Quantity, value_in
from ledare.spec.conditions import Condition
from ledare.spec.measurements import comparator, program
from ledare.spec.measurements import figure as shown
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


def _read(
    parameters: ComparatorOffsetParameters, fixture: Fixture, results: Results
) -> tuple[comparator.Reading, comparator.Scan]:
    """Reads the scan's per-cycle input differences, final output differences
    and decisions, shared by `extract` and `show`."""
    (result,) = results.sessions[0]
    reading = _reading(parameters, fixture)
    count = len(_scan(parameters))
    return reading, comparator.scan(result, fixture, reading, count)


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
        _, scanned = _read(parameters, fixture, results)
        found = comparator.offset(
            scanned.decided,
            scanned.at_edges,
            value_in(parameters.span, "V"),
        )
        return ComparatorOffsetResult(offset=Quantity(value=found, unit="V"))

    def show(
        self,
        parameters: ComparatorOffsetParameters,
        fixture: Fixture,
        results: Results,
        result: ComparatorOffsetResult,
    ) -> shown.Figure:
        """Each scan cycle's signed output difference at evaluation end
        against its input difference at the clock's rising edge, with
        half-supply references and `offset` anchored on x."""
        reading, scanned = _read(parameters, fixture, results)
        half_supply = reading.supply / 2
        neg, pos = comparator.offset_bracket(
            scanned.decided, value_in(parameters.span, "V")
        )
        offset_v = value_in(result.offset, "V")
        references = [
            shown.reference("y", half_supply, "+half supply"),
            shown.reference("y", -half_supply, "−half supply"),
        ]
        markers: list[shown.Marker] = []
        if math.isfinite(offset_v):
            markers.append(shown.marker(offset_v, 0.0, "offset", "offset"))
            references.append(shown.reference("x", offset_v, ""))
        undecided_count = sum(1 for i in range(neg + 1, pos) if scanned.decided[i] == 0)
        missing_negative = math.isnan(scanned.finals[neg])
        undecided_phrase = (
            "an undecided cycle" if undecided_count == 1 else "undecided cycles"
        )
        bracket_note = ""
        if missing_negative and undecided_count:
            bracket_note = (
                " This call's bracket starts at a missing (NaN) output and "
                f"passes over {undecided_phrase}."
            )
        elif missing_negative:
            bracket_note = " This call's bracket starts at a missing (NaN) output."
        elif undecided_count:
            bracket_note = f" This call's bracket passes over {undecided_phrase}."
        caption = (
            "Each point is one cycle's signed output difference at evaluation "
            "end against its input difference at the clock's rising edge; "
            "offset is the midpoint of the first change from a cycle that "
            "decides negative to one that decides positive, passing over "
            "undecided cycles."
            f"{bracket_note}"
        )
        return shown.figure(
            [
                shown.panel(
                    shown.axis("input difference at clock edge", "V"),
                    shown.axis("output difference", "V"),
                    [shown.points("scan", scanned.at_edges, scanned.finals)],
                    markers=markers,
                    references=references,
                )
            ],
            caption,
            [shown.place("offset", 0, "x")],
        )


if __name__ == "__main__":
    program.serve(ComparatorOffset())
