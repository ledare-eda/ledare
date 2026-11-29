# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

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

`DecisionThreshold.show` draws the final stage's two edge scans (the only
stage's sessions that `show` receives), their signed output differences at
evaluation end against the sources' input differences, with half-supply
references, `lower`, `upper`, the bracket and `half_width` marked, and an
opening x range framing the edge scans.
"""

from __future__ import annotations

import math
from collections.abc import Sequence

import numpy as np
import numpy.typing as npt

from blocks.strongarm.measurements.decision_threshold_pb2 import (
    DecisionThresholdParameters,
    DecisionThresholdResult,
    DecisionThresholdState,
)
from ledare import analysis
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.simulator import Result
from ledare.spec.conditions import Condition
from ledare.spec.measurements import comparator, program
from ledare.spec.measurements import figure as shown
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


def _grounds(fixture: Fixture) -> frozenset[str]:
    """The ground port names of `fixture`'s testbench module."""
    return frozenset(
        port.name
        for port in fixture.testbench.module.ports
        if port.role == circuit_pb2.Port.GROUND
    )


def _net_voltage(
    result: Result, net: str, grounds: frozenset[str]
) -> npt.NDArray[np.float64]:
    """The voltage of testbench net `net` in `result`, zero for ground."""
    if net in grounds:
        return np.zeros(len(result.x), dtype=np.float64)
    return np.real(result.v(net)).astype(np.float64)


def _edge_scan_points(
    result: Result,
    parameters: DecisionThresholdParameters,
    fixture: Fixture,
    reading: comparator.Reading,
) -> tuple[list[float], list[float]]:
    """The sources' input differences at the clock's rising edges and the
    signed output differences at evaluation end for one final-stage edge
    scan (`_EDGE_POINTS` cycles after discarding the warm-up cycle)."""
    timing = reading.timing
    rising = timing.rising(1 + _EDGE_POINTS)
    end = float(result.x[-1])
    until = rising[-1] + timing.width
    if until > end * (1 + 1e-12):
        raise ValueError(
            f"the transient ends at {end:g} s, before {until:g} s, where its "
            "cycles are read"
        )
    grounds = _grounds(fixture)
    pos_source = fixture.source(parameters.positive_source).voltage_source
    neg_source = fixture.source(parameters.negative_source).voltage_source
    v_pos = _net_voltage(result, pos_source.p, grounds) - _net_voltage(
        result, pos_source.n, grounds
    )
    v_neg = _net_voltage(result, neg_source.p, grounds) - _net_voltage(
        result, neg_source.n, grounds
    )
    driven = (v_pos - v_neg) - (pos_source.value.dc - neg_source.value.dc)
    outputs = np.real(result.v(fixture.net(reading.positive_output))) - np.real(
        result.v(fixture.net(reading.negative_output))
    )
    xs = [analysis.value_at(result.x, driven, start) for start in rising[1:]]
    ys = [
        analysis.value_at(result.x, outputs, start + timing.width)
        for start in rising[1:]
    ]
    return xs, ys


# Relative and absolute tolerances matching `figure.check` for a placed field's
# marker coordinate (`ledare/spec/measurements/figure.py`).
_MATCH_REL_TOL = 1e-9
_MATCH_ABS_TOL = 1e-15


def _match_point(
    xs: Sequence[float], ys: Sequence[float], target_x: float
) -> tuple[float, float] | None:
    """The finite `(x, y)` in `(xs, ys)` whose `x` is closest to `target_x`
    within `figure.check`'s placed-field tolerance, or None if none matches."""
    best_dist = math.inf
    best_point: tuple[float, float] | None = None
    for x, y in zip(xs, ys, strict=True):
        if not (math.isfinite(x) and math.isfinite(y)):
            continue
        if not math.isclose(
            x, target_x, rel_tol=_MATCH_REL_TOL, abs_tol=_MATCH_ABS_TOL
        ):
            continue
        dist = abs(x - target_x)
        if dist < best_dist:
            best_dist = dist
            best_point = (x, y)
    return best_point


def _unexpected_decision(decision: int, expected: int) -> str | None:
    """The observation when a final-scan cycle at a bound does not decide
    `expected` (`-1` at lower, `1` at upper), or None when it does."""
    if decision == expected:
        return None
    if decision == 0:
        return "is undecided"
    return "decides positive" if decision > 0 else "decides negative"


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

    def show(
        self,
        parameters: DecisionThresholdParameters,
        fixture: Fixture,
        results: Results,
        result: DecisionThresholdResult,
    ) -> shown.Figure:
        """Final-stage edge scans about the fine bracket's ends: each
        measured cycle's signed output difference at evaluation end against
        its sources' input difference, with half-supply references, `lower`,
        `upper` and `half_width` marked, and an opening x range framing the
        edge scans."""
        if len(results.sessions) != 2:
            raise ValueError(
                f"DecisionThreshold expects 2 final-stage edge-scan sessions, "
                f"got {len(results.sessions)}"
            )
        (lower_tran,) = results.sessions[0]
        (upper_tran,) = results.sessions[1]
        reading = _reading(parameters, fixture)
        half_supply = reading.supply / 2
        lower_xs, lower_ys = _edge_scan_points(lower_tran, parameters, fixture, reading)
        upper_xs, upper_ys = _edge_scan_points(upper_tran, parameters, fixture, reading)
        lower_v = value_in(result.lower, "V")
        upper_v = value_in(result.upper, "V")
        midpoint_v = value_in(result.midpoint, "V")
        half_width_v = value_in(result.half_width, "V")

        curves: list[shown.Curve] = [
            shown.points("lower scan", lower_xs, lower_ys),
            shown.points("upper scan", upper_xs, upper_ys),
        ]
        has_bracket = math.isfinite(lower_v) and math.isfinite(upper_v)
        if has_bracket:
            curves.append(shown.curve("bracket", [lower_v, upper_v], [0.0, 0.0]))

        references: list[shown.Reference] = [
            shown.reference("y", half_supply, "+half supply"),
            shown.reference("y", -half_supply, "−half supply"),
        ]
        markers: list[shown.Marker] = []
        fields: list[shown.FieldPlace] = []
        lower_missing = False
        upper_missing = False
        lower_obs: str | None = None
        upper_obs: str | None = None
        if math.isfinite(lower_v):
            lower_pt = _match_point(lower_xs, lower_ys, lower_v)
            if lower_pt is None:
                lower_pt = _match_point(upper_xs, upper_ys, lower_v)
            if lower_pt is None:
                lower_x, lower_y = lower_v, 0.0
                lower_missing = True
            else:
                lower_x, lower_y = lower_pt
                lower_obs = _unexpected_decision(
                    comparator.decision_of(lower_y, reading.supply), -1
                )
            markers.append(shown.marker(lower_x, lower_y, "lower", "lower"))
            fields.append(shown.place("lower", 0, "x"))
            references.append(shown.reference("x", lower_x, ""))
        if math.isfinite(upper_v):
            upper_pt = _match_point(upper_xs, upper_ys, upper_v)
            if upper_pt is None:
                upper_pt = _match_point(lower_xs, lower_ys, upper_v)
            if upper_pt is None:
                upper_x, upper_y = upper_v, 0.0
                upper_missing = True
            else:
                upper_x, upper_y = upper_pt
                upper_obs = _unexpected_decision(
                    comparator.decision_of(upper_y, reading.supply), 1
                )
            markers.append(shown.marker(upper_x, upper_y, "upper", "upper"))
            fields.append(shown.place("upper", 0, "x"))
            references.append(shown.reference("x", upper_x, ""))
        has_half_width = (
            has_bracket and math.isfinite(midpoint_v) and math.isfinite(half_width_v)
        )
        if has_half_width:
            markers.append(
                shown.marker(
                    midpoint_v,
                    0.0,
                    "half-width",
                    "half_width",
                    value=result.half_width,
                )
            )

        open_values = [
            v for v in (*lower_xs, *upper_xs, lower_v, upper_v) if math.isfinite(v)
        ]
        open_x = shown.open_around(open_values, margin=0.1) if open_values else None

        parts = [
            "Final-stage scans about the fine bracket's lower and upper ends "
            "(warm-up cycles discarded): each point is one cycle's signed "
            "output difference at evaluation end against its sources' input "
            "difference. Decisions require at least half the supply in "
            "magnitude; points between the half-supply lines are undecided."
        ]
        if has_half_width:
            parts.append(
                "The bracket joins lower and upper with half-width marked at "
                "their midpoint."
            )
        elif has_bracket:
            parts.append("The bracket joins lower and upper.")
        if lower_missing and upper_missing:
            parts.append("No cycle of the final scans stands at lower or upper.")
        elif lower_missing:
            parts.append("No cycle of the final scans stands at lower.")
        elif upper_missing:
            parts.append("No cycle of the final scans stands at upper.")
        if lower_obs and upper_obs:
            parts.append(
                f"In this call, the final scan's cycle at lower {lower_obs} "
                f"and the cycle at upper {upper_obs}."
            )
        elif lower_obs:
            parts.append(f"In this call, the final scan's cycle at lower {lower_obs}.")
        elif upper_obs:
            parts.append(f"In this call, the final scan's cycle at upper {upper_obs}.")
        if result.undecided == 0:
            parts.append("The fine scan had no undecided cycles inside the bracket.")
        elif result.undecided == 1:
            parts.append("The fine scan had 1 undecided cycle inside the bracket.")
        else:
            parts.append(
                f"The fine scan had {result.undecided} undecided cycles inside "
                "the bracket."
            )
        return shown.figure(
            [
                shown.panel(
                    shown.axis("sources' input difference", "V"),
                    shown.axis("output difference", "V"),
                    curves,
                    markers=markers,
                    references=references,
                    open_x=open_x,
                )
            ],
            " ".join(parts),
            fields,
        )


if __name__ == "__main__":
    program.serve(DecisionThreshold())
