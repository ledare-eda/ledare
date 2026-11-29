# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""RegenerationOffset: a clocked comparator's input-referred offset from
where its latch's regeneration starts, which resolves far smaller changes
than a scan of its decisions, as a gradient across the die makes to the
offset without mismatch (comparator.py, which states its fixture, its
stimulus and its reading).

A search of several stages, each one transient of four cycles: one whose
input is the stage's middle plus `warm_up` of its steps, which starts from
the initial operating point, then the middle less a step, the middle, and
the middle plus a step. The outputs' difference in each of the three at
one time after the clock's rising edge, when the first one's to do so has
reached `fraction` of the supply, against the inputs' difference at the
edge, is a line that crosses zero at the offset (`comparator.regeneration`).
The first stage, about 0 and `span` either way, finds it within about
`span` of 0; each later one, `step` either way of what the one before
found, until it is within `centred` of the middle cycle's input at the
edge, or `centrings` of them have centred it. A stage whose offset is
outside its cycles' inputs raises: a latch beyond its linear start.
"""

from __future__ import annotations

import numpy as np

from ledare.quantity.quantity import Quantity, value_in
from ledare.spec.conditions import Condition
from ledare.spec.measurements import comparator, program
from ledare.spec.measurements.measurement_type import (
    Done,
    Fixture,
    Results,
    Simulation,
    Step,
)
from ledare.spec.measurements.regeneration_offset_pb2 import (
    RegenerationOffsetParameters,
    RegenerationOffsetResult,
    RegenerationOffsetState,
)

# The most stages that centre the offset after the first, which the type's
# description states, its `max_stages` less one.
MAX_CENTRINGS = 3


def _reading(
    parameters: RegenerationOffsetParameters, fixture: Fixture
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


def _checked(parameters: RegenerationOffsetParameters) -> None:
    """Raises ValueError for a search that can't run as its parameters
    state it."""
    span = value_in(parameters.span, "V")
    step = value_in(parameters.step, "V")
    centred = value_in(parameters.centred, "V")
    fraction = value_in(parameters.fraction, "1")
    if not all(np.isfinite((span, step, centred, fraction))):
        raise ValueError("the search's span, step, centring and fraction are finite")
    if not (span > 0 and step > 0 and centred > 0):
        raise ValueError(
            f"stages {span:g} V and {step:g} V either way of their middle, centred "
            f"within {centred:g} V, each more than 0"
        )
    if not 0 <= parameters.centrings <= MAX_CENTRINGS:
        raise ValueError(
            f"{parameters.centrings} centrings, of at most {MAX_CENTRINGS}, the "
            "type's stages less its first"
        )
    if not 0 < fraction < 0.5:
        raise ValueError(
            f"the outputs read at {fraction:g} of the supply, early in the "
            "regeneration, before they are half the supply apart, a decision"
        )


class RegenerationOffset:
    """A clocked comparator's offset from where its regeneration starts."""

    parameters = RegenerationOffsetParameters
    result = RegenerationOffsetResult
    max_stages = 1 + MAX_CENTRINGS

    def _stage(
        self,
        parameters: RegenerationOffsetParameters,
        fixture: Fixture,
        middle: float,
        step: float,
        refinements: int,
    ) -> Step:
        """The stage about `middle`, `step` either way, after
        `refinements` centrings."""
        timing = _reading(parameters, fixture).timing
        differences = [
            middle + parameters.warm_up * step,
            middle - step,
            middle,
            middle + step,
        ]
        return Step(
            simulations=(
                Simulation(
                    analyses=(comparator.transient(timing, len(differences)),),
                    drives=comparator.stepped(
                        fixture,
                        parameters.positive_source,
                        parameters.negative_source,
                        differences,
                        timing,
                    ),
                ),
            ),
            state=RegenerationOffsetState(refinements=refinements),
        )

    def plan(
        self,
        parameters: RegenerationOffsetParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Step:
        _checked(parameters)
        return self._stage(parameters, fixture, 0.0, value_in(parameters.span, "V"), 0)

    def advance(
        self,
        parameters: RegenerationOffsetParameters,
        fixture: Fixture,
        condition: Condition,
        results: Results,
    ) -> Step | Done:
        state = results.state
        assert isinstance(state, RegenerationOffsetState)
        (result,) = results.sessions[0]
        found, middle = comparator.regeneration(
            result,
            fixture,
            _reading(parameters, fixture),
            value_in(parameters.fraction, "1"),
        )
        if state.refinements == parameters.centrings or (
            state.refinements > 0
            and abs(found - middle) <= value_in(parameters.centred, "V")
        ):
            return Done(state=RegenerationOffsetState(offset_v=found))
        return self._stage(
            parameters,
            fixture,
            found,
            value_in(parameters.step, "V"),
            state.refinements + 1,
        )

    def extract(
        self,
        parameters: RegenerationOffsetParameters,
        fixture: Fixture,
        results: Results,
    ) -> RegenerationOffsetResult:
        state = results.state
        assert isinstance(state, RegenerationOffsetState)
        return RegenerationOffsetResult(offset=Quantity(value=state.offset_v, unit="V"))


if __name__ == "__main__":
    program.serve(RegenerationOffset())
