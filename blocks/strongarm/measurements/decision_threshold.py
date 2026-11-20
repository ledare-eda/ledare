"""DecisionThreshold, the StrongARM's own measurement type: its decision
threshold without extrapolating its regeneration, a bracket of decisions
in its sources' difference, from three stages of scans. One user
(proposals/done/measurements.md, "Custom types").

A 41-point scan over +/-10 mV locates the transition; a scan at steps of
at most 25 uV over +/-0.75 mV about it, or a fine step more than its
half-width where that is wider, refines the bracket; and a scan at
6.25 uV about each of the bracket's ends, from a fine step below it to a
fine step above, refines that end (`_refined_bracket`). Each scan discards
a warm-up cycle at its highest input, so that its first measured cycle
too follows a full reset. Its fixture, its stimulus and its reading of
decisions are the library's comparators' (ledare/spec/measurements/
comparator.py); its differences are the sources', which drive the
StrongARM's inputs directly.
"""

from __future__ import annotations

import math
from collections.abc import Sequence

import numpy as np

from blocks.strongarm.measurements.decision_threshold_pb2 import (
    DecisionThresholdParameters,
    DecisionThresholdResult,
    DecisionThresholdState,
)
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Result
from ledare.spec.conditions import Condition
from ledare.spec.measurements import comparator, program
from ledare.spec.measurements.measurement_type import (
    Done,
    Fixture,
    Results,
    Simulation,
    Step,
)

# The coarse scan, and the fine scan's step and its least half-width.
_COARSE = [float(v) for v in np.linspace(-10e-3, 10e-3, 41)]
_FINE_STEP = 25e-6
_FINE_HALF = 0.75e-3
# The step of the scans that refine each end of the fine scan's bracket, a
# quarter of the fine step, each from a fine step below the end to a fine
# step above it. At the fine step alone each end stood up to a step
# outside the last negative or the first positive decision, so the
# half-width read up to 25 uV wide: the four tracks' 150 uV on sky130A
# after layout, its guard, where the ends found so give 134 uV, for 18
# cycles more than the 104 of the two scans before them
# (proposals/done/diffusion_stress.md).
_EDGE_STEP = 6.25e-6
_EDGE_POINTS = 2 * round(_FINE_STEP / _EDGE_STEP)

# A cycle's input, the sources' difference, and its decision.
Decided = tuple[float, int]


def offset_bracket(
    lower: float, upper: float, undecided: int = 0
) -> DecisionThresholdResult:
    """The bracket of the threshold between a negative decision at `lower`
    and a positive one at `upper`, in volts, with `undecided` cycles
    between them: its midpoint and half-width too."""
    return DecisionThresholdResult(
        lower=Quantity(value=lower, unit="V"),
        upper=Quantity(value=upper, unit="V"),
        midpoint=Quantity(value=(lower + upper) / 2, unit="V"),
        half_width=Quantity(value=(upper - lower) / 2, unit="V"),
        undecided=undecided,
    )


def fine_scan(bracket: DecisionThresholdResult) -> list[float]:
    """The inputs of the scan that refines `bracket`, a coarse scan's:
    about its midpoint, at steps of at most _FINE_STEP, over 0.75 mV
    either way, or a fine step more than its half-width where that is
    wider."""
    half = max(_FINE_HALF, bracket.half_width.value + _FINE_STEP)
    steps = math.ceil(2 * half / _FINE_STEP)
    return [
        float(v)
        for v in np.linspace(
            bracket.midpoint.value - half, bracket.midpoint.value + half, steps + 1
        )
    ]


def edge_scans(bracket: DecisionThresholdResult) -> tuple[list[float], list[float]]:
    """The inputs of the scans that refine `bracket`'s ends, a fine
    scan's, increasing at _EDGE_STEP: from a fine step below its lower end
    to the last before the fine scan's next input above it, and from the
    first after the fine scan's input below its upper end to a fine step
    above it."""
    lower = [
        bracket.lower.value - _FINE_STEP + k * _EDGE_STEP for k in range(_EDGE_POINTS)
    ]
    upper = [
        bracket.upper.value + _FINE_STEP - k * _EDGE_STEP for k in range(_EDGE_POINTS)
    ][::-1]
    return lower, upper


def _ordered(scan: Sequence[Decided]) -> bool:
    """Whether no negative decision follows a positive one in the
    increasing scan `scan`."""
    positive = False
    for _, decision in scan:
        if decision == 1:
            positive = True
        elif decision == -1 and positive:
            return False
    return True


def refined_bracket(
    fine: DecisionThresholdResult,
    lower: Sequence[Decided],
    upper: Sequence[Decided],
) -> DecisionThresholdResult:
    """`fine`, a fine scan's bracket, its lower end raised to the last
    negative decision of `lower`, the scan about it, and its upper end
    lowered to the first positive decision of `upper`, the scan about it
    (`edge_scans`). A scan whose decisions contradict each other or the
    fine scan's, a negative after a positive, a positive at or below the
    fine lower end, or a negative at or above its upper end, refines
    nothing; and where the two scans' decisions together contradict each
    other, a negative at or above a positive, neither does. No input of
    the fine scan stands between an end and its refinement, so the
    undecided cycles inside are the fine scan's."""
    valid_lower = _ordered(lower) and not any(
        d == 1 and v <= fine.lower.value for v, d in lower
    )
    valid_upper = _ordered(upper) and not any(
        d == -1 and v >= fine.upper.value for v, d in upper
    )
    scans = [s for s, valid in ((lower, valid_lower), (upper, valid_upper)) if valid]
    negatives = [fine.lower.value] + [v for s in scans for v, d in s if d == -1]
    positives = [fine.upper.value] + [v for s in scans for v, d in s if d == 1]
    if max(negatives) >= min(positives):
        return fine
    low = max([fine.lower.value] + [v for v, d in lower if valid_lower and d == -1])
    high = min([fine.upper.value] + [v for v, d in upper if valid_upper and d == 1])
    return offset_bracket(low, high, fine.undecided)


def decision_bracket(scan: Sequence[Decided]) -> DecisionThresholdResult:
    """The last negative and the first positive of an increasing scan.
    Refuses missing transitions, invalid decisions and nonmonotonic scans
    rather than return a reassuring midpoint of an ambiguous result."""
    lower: float | None = None
    upper: float | None = None
    previous = float("-inf")
    for difference, decision in scan:
        if not math.isfinite(difference) or difference <= previous:
            raise ValueError(
                "threshold scan inputs must be finite and strictly increasing"
            )
        previous = difference
        if decision == -1:
            if upper is not None:
                raise ValueError(
                    "nonmonotonic threshold scan: a negative decision follows a positive one"
                )
            lower = difference
        elif decision == 1:
            if upper is None:
                upper = difference
        elif decision != 0:
            raise ValueError(f"invalid threshold decision {decision}")
    if lower is None or upper is None or lower >= upper:
        raise ValueError(
            "threshold scan has no resolved negative-to-positive transition"
        )
    undecided = sum(
        decision == 0 and lower < difference < upper for difference, decision in scan
    )
    return offset_bracket(lower, upper, undecided)


def _reading(
    parameters: DecisionThresholdParameters, fixture: Fixture
) -> comparator.Reading:
    """What the type reads of `fixture`: its decisions alone, which its
    outputs, its clock and its supply give."""
    comparator.check_reading(
        fixture,
        (
            parameters.positive_source,
            parameters.negative_source,
            parameters.positive_output,
            parameters.negative_output,
        ),
    )
    return comparator.Reading(
        positive_output=parameters.positive_output,
        negative_output=parameters.negative_output,
        timing=comparator.clock(fixture, parameters.clock),
        supply=comparator.supply_voltage(fixture, parameters.supply),
    )


def _scanned(
    result: Result,
    fixture: Fixture,
    reading: comparator.Reading,
    differences: Sequence[float],
) -> list[Decided]:
    """The decisions of the scan at `differences`, after its warm-up
    cycle, of one transient, `result`."""
    decided = comparator.decisions(result, fixture, reading, len(differences) + 1)
    return list(zip(differences, decided[1:], strict=True))


class DecisionThreshold:
    """The StrongARM's decision threshold, a bracket of its decisions."""

    parameters = DecisionThresholdParameters
    result = DecisionThresholdResult
    max_stages = 3

    def _scan(
        self,
        parameters: DecisionThresholdParameters,
        fixture: Fixture,
        differences: Sequence[float],
    ) -> Simulation:
        """The scan at `differences`, after a warm-up cycle at its highest
        input."""
        timing = _reading(parameters, fixture).timing
        cycles = [differences[-1], *differences]
        return Simulation(
            analyses=(
                comparator.transient(
                    timing,
                    len(cycles),
                    value_in(parameters.max_step, "s")
                    if parameters.HasField("max_step")
                    else None,
                    parameters.gear,
                ),
            ),
            drives=comparator.stepped(
                fixture,
                parameters.positive_source,
                parameters.negative_source,
                cycles,
                timing,
            ),
        )

    def plan(
        self,
        parameters: DecisionThresholdParameters,
        fixture: Fixture,
        condition: Condition,
    ) -> Step:
        """The coarse scan, the search's first stage."""
        return Step(
            simulations=(self._scan(parameters, fixture, _COARSE),),
            state=DecisionThresholdState(differences=_COARSE),
        )

    def advance(
        self,
        parameters: DecisionThresholdParameters,
        fixture: Fixture,
        condition: Condition,
        results: Results,
    ) -> Step | Done:
        """The fine scan about the coarse scan's bracket, then the scans
        about the fine scan's ends, then their refinement."""
        state = results.state
        assert isinstance(state, DecisionThresholdState)
        reading = _reading(parameters, fixture)
        if state.edges:
            fine = offset_bracket(state.lower, state.upper, state.undecided)
            lower, upper = (
                _scanned(session[0], fixture, reading, scan)
                for session, scan in zip(
                    results.sessions, edge_scans(fine), strict=True
                )
            )
            found = refined_bracket(fine, lower, upper)
            return Done(
                state=DecisionThresholdState(
                    lower=found.lower.value,
                    upper=found.upper.value,
                    undecided=found.undecided,
                )
            )
        (result,) = results.sessions[0]
        found = decision_bracket(
            _scanned(result, fixture, reading, list(state.differences))
        )
        if state.fine:
            lower, upper = edge_scans(found)
            return Step(
                simulations=(
                    self._scan(parameters, fixture, lower),
                    self._scan(parameters, fixture, upper),
                ),
                state=DecisionThresholdState(
                    fine=True,
                    edges=True,
                    lower=found.lower.value,
                    upper=found.upper.value,
                    undecided=found.undecided,
                ),
            )
        fine = fine_scan(found)
        return Step(
            simulations=(self._scan(parameters, fixture, fine),),
            state=DecisionThresholdState(differences=fine, fine=True),
        )

    def extract(
        self,
        parameters: DecisionThresholdParameters,
        fixture: Fixture,
        results: Results,
    ) -> DecisionThresholdResult:
        state = results.state
        assert isinstance(state, DecisionThresholdState)
        return offset_bracket(state.lower, state.upper, state.undecided)


if __name__ == "__main__":
    program.serve(DecisionThreshold())
