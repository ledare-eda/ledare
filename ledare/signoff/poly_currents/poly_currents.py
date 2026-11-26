"""The poly checks: each run of a layout's poly that carries a DC current,
at its use's supplies, against the figures of the PDK's answer to the
hazard that the check holds (`PolyCurrents` in ledare/pdk/signoff.proto),
which its sign-off file gives (`signoff.load`), filled from Ledare's
estimates where it leaves one out (`check_estimates.filled`):
`poly_currents`, the most current per um of a run's width, and
`narrow_poly`, a guideline, the least width of a run whose DC drop between
its ends is critical, at a drop figure or above, each a check of its own
with its own action and test, which `measure_target` is given the hazard
of, as the resistor current check holds the current that a PDK prefers
beside its limit (signoff/resistor_currents/resistor_currents.py).

Poly is meshed in each net's network as the electromigration check meshes
metal, at poly's resistance per square, which the sign-off file gives
(`Signoff.poly_resistance`), joined to the net's metal by its contacts, a
gate's current entering it over its channel and a resistor's each head of
poly where its body meets it (ledare/signoff/electromigration/poly.py),
so that a run of poly carries what flows through it however it is drawn: a
resistor's head its current, a run that joins two pieces of a net's metal
what one of them leads out through the other, one beside metal its share of
the metal's current, whose drop is then the metal's. The electromigration
check's own network joins nothing through poly, as none of its limits
holds poly.

It reads the electromigration check's pool, as the resistor current check
does: at each DC state that the block's spec declares, at every condition
of its use, each device's current into each terminal
(ledare/signoff/electromigration/simulation.py's `prepared`), so that the
check simulates nothing of its own. A run that carries less than 1 pA at
every state is left out as leakage (`FLOOR`). The check reads no activity
(`ACTIVITIES_UNCHECKED`): a current figure that its source states without
saying whether it is an average, an RMS or a peak holds a DC current, as
the resistor current check reads one, a drop that is critical is a DC
one, and a gate's current over an activity is its charge, which reverses.

The report (`PolyCurrentsReport`, poly_currents_report.proto) says what ran:
the source, the conditions, the DC states and the activities, how many
shapes of poly the cell has, poly's resistance, each net's worst run
against the figures and every run that
carries a DC current, by its name in `known_violations` (the net, as the
cell names it, "vdd", a placed block's other nets by their path,
"X1/mid"); each figure that is Ledare's estimate (`estimated`); and what
the spec declares and refuses, which the test holds the target's opt-out
to. The test's verdict is poly_currents_reading.py's, a library apart; the
actions' programs are poly_currents_main.py and
signoff/narrow_poly_main.py.
"""

from __future__ import annotations

import math
from collections import defaultdict
from collections.abc import Sequence

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.layout.fingers import FingerError
from ledare.layout.tech import Resistances, Tech
from ledare.pdk import check_estimates, figures, pdk_pb2, signoff_pb2
from ledare.pdk.pdk import Pdk
from ledare.quantity import quantity
from ledare.signoff import holding, pool_measuring
from ledare.signoff.electromigration import ties
from ledare.signoff.electromigration.entering import Waveforms
from ledare.signoff.electromigration.poly import POLY, Run, measure_poly
from ledare.signoff.electromigration.shapes import Flat
from ledare.signoff.holding import MA_PER_UM, tolerance
from ledare.signoff.poly_currents import poly_currents_report_pb2
from ledare.signoff.readings import Readings, described
from ledare.sim.tolerances import STATIC_RELTOL

# The hazards, their fields of `Signoff`, which name the checks in
# `known_violations` and `unchecked` too, each with its figure's field of
# `PolyFigure`.
CURRENTS = "poly_currents"
NARROW = "narrow_poly"
FIGURES = {CURRENTS: "at_most", NARROW: "least_width_multiple"}

# `narrow_poly`'s second figure's field of `PolyFigure`, its drop figure.
DROP = "drop"

# The unit in which the check reads each figure of `PolyFigure` that is a
# quantity; a multiple is a number.
UNITS = {"at_most": "mA/um", DROP: "mV"}

# Why the check reads no activity, which the report says.
ACTIVITIES_UNCHECKED = (
    "the check holds the DC states alone: the figure's source doesn't say "
    "whether it is an average, an RMS or a peak, a drop that is critical is a "
    "DC one, and a gate's current over an activity is its charge, which "
    "reverses"
)

# A width that is the figure's, on the grid, isn't narrower than it.
_EXACT = 1e-9

_Report = poly_currents_report_pb2.PolyCurrentsReport


class PolyCurrentsError(ValueError):
    """An answer that the check can't hold a run of poly to."""


def resistances(given: pdk_pb2.LayerResistance, pdk: str) -> dict[Resistances, float]:
    """Poly's resistance per square at each set of resistances, in ohms, as
    the PDK's sign-off file gives it (`Signoff.poly_resistance`). Raises
    PolyCurrentsError where it gives none, or one of another layer."""
    if (
        given.layer != POLY
        or not given.HasField("typical")
        or not quantity.value_in(given.typical, "ohm") > 0
    ):
        raise PolyCurrentsError(
            f"{pdk}'s sign-off file gives no resistance of {POLY} "
            "(signoff.poly_resistance)"
        )
    return {
        "typical": quantity.value_in(given.typical, "ohm"),
        "high": quantity.value_in(given.high, "ohm"),
        "low": quantity.value_in(given.low, "ohm"),
    }


def _figure(
    figure: signoff_pb2.PolyFigure, field: str, hazard: str, pdk: str
) -> float | str:
    """The figure of `field` that `figure`, of the PDK's answer to `hazard`,
    gives, in its unit of `UNITS`, or the reason why the source gives none,
    a string. Raises PolyCurrentsError where it gives another figure, or
    none."""
    which = figure.WhichOneof("figure")
    if which == "unchecked":
        return figure.unchecked.reason
    if which != field:
        raise PolyCurrentsError(
            f"{pdk}'s answer to {hazard} gives {which or 'no figure'}, not its {field}"
        )
    if field in UNITS:
        return quantity.value_in(getattr(figure, field), UNITS[field])
    value: float = getattr(figure, field)
    return value


def _run(
    found: Run, ratio: float, over: bool, critical: bool
) -> poly_currents_report_pb2.PolyRun:
    return poly_currents_report_pb2.PolyRun(
        ma=found.ma,
        ma_per_um=found.ma_per_um,
        width_um=found.width_um,
        narrowest_um=found.narrowest_um,
        x_um=found.x_um,
        y_um=found.y_um,
        state=found.at.state,
        condition=found.at.condition,
        resistances=found.resistances,
        exit=found.exit,
        shapes=list(found.shapes),
        instance=found.instance,
        instance_net=found.instance_net,
        ratio=ratio,
        over=over,
        drop_mv=found.drop_mv,
        drop_state=found.drop_at.state if found.drop_at else "",
        drop_condition=found.drop_at.condition if found.drop_at else "",
        drop_resistances=found.drop_resistances,
        drop_exit=found.drop_exit,
        critical=critical,
        judged_ma_per_um=found.judged_ma_per_um,
        judged_drop_mv=found.judged_drop_mv,
    )


def listed(
    rated: Sequence[tuple[float, bool, bool, Run]],
) -> list[tuple[float, bool, bool, Run]]:
    """A net's runs held to the current per um, `rated` (`held`), listed:
    those over first, then the rest, each from the worst ratio down, the
    first in the net's order of tied ones first (ties.py's `ordered`), so
    that a solver's rounding orders no run before another. Where a ratio
    is NaN, which orders against none, the whole net as base's sort listed
    it, from the worst down where it can compare, the over not apart."""
    if any(math.isnan(r[0]) for r in rated):
        return sorted(rated, key=lambda r: -r[0])
    ratios = np.array([r[0] for r in rated], dtype=float)
    finite = ratios[np.isfinite(ratios)]
    zero = ties.noise(float(np.abs(finite).max())) if finite.size else 0.0
    found: list[tuple[float, bool, bool, Run]] = []
    for over in (True, False):
        those = [k for k, r in enumerate(rated) if r[1] == over]
        found.extend(rated[k] for k in ties.ordered(those, ratios, zero))
    return found


def critical(drop_mv: float, figure_mv: float) -> bool:
    """Whether a run's DC drop, `drop_mv`, is critical: at `figure_mv`, the
    drop figure, or above."""
    return drop_mv >= figure_mv * (1 - _EXACT)


def held(
    runs: Sequence[Run],
    hazard: str,
    figure: float,
    least_um: float = 0.0,
    drop_mv: float = 0.0,
) -> list[poly_currents_report_pb2.PolyNet]:
    """`runs`, by net, in their order, each net held to `figure`, the
    hazard's: `poly_currents`' current per um, each run's ratio to it and
    over it beyond its tolerance, the operating point's reltol of itself
    (tolerances.py's `STATIC_RELTOL`), as the resistor current check holds a
    resistor's; `narrow_poly`'s multiple of `least_um`, the poly layer's
    least width, each run's ratio that width over its narrowest, over it
    where it is narrower and its drop is critical, at `drop_mv` or above
    (`critical`), the net's ratio its worst of those, 0 where none is. Each
    is held by the figures that the run judged (`Run.judged`), and the net
    by its runs' as before; the runs are listed by their verdicts, the over
    first, each from the worst down, the first of tied ones first
    (electromigration/ties.py's `ordered`)."""
    by_net: dict[str, list[Run]] = defaultdict(list)
    for run in runs:
        by_net[run.net].append(run)
    found: list[poly_currents_report_pb2.PolyNet] = []
    for net, theirs in by_net.items():
        # Each run's ratio, whether it is over, and whether its drop is
        # critical, by which the worst is ordered first.
        rated: list[tuple[float, bool, bool, Run]] = []
        if hazard == CURRENTS:
            limit = figure
            for run in theirs:
                ma_per_um = run.judged[0]
                beyond = ma_per_um - tolerance(STATIC_RELTOL, MA_PER_UM, ma_per_um)
                holds = holding.held(ma_per_um, limit, beyond)
                rated.append((float(holds.ratio), bool(holds.over), False, run))
            judged = sorted(rated, key=lambda r: -r[0])
            ratio, over = judged[0][0], judged[0][1]
            ordered = listed(rated)
        else:
            limit = figure * least_um
            for run in theirs:
                width = limit / run.narrowest_um
                drop = critical(run.judged[1], drop_mv)
                rated.append((width, drop and width > 1 + _EXACT, drop, run))
            ordered = sorted(rated, key=lambda r: (not r[2], -r[0]))
            ratio = max((r[0] for r in rated if r[2]), default=0.0)
            over = any(r[1] for r in rated)
        entry = poly_currents_report_pb2.PolyNet(
            item=net, limit=limit, ratio=ratio, over=over
        )
        entry.runs.extend(
            _run(run, r, beyond, drop) for r, beyond, drop, run in ordered
        )
        found.append(entry)
    return found


def poly_shapes(cell: Cell) -> int:
    """How many shapes of poly `cell` has, flat, the layer that the checks
    mesh (`POLY`): its gates and its resistors' heads among them."""
    return sum(shape.layer == POLY for _, shape in cell.flat())


def measure_target(
    cell: Cell,
    package: circuit_pb2.Package,
    pdk: Pdk,
    hazard: str,
    answers: check_estimates.Filled[signoff_pb2.Signoff],
    readings: Readings,
    target: str,
) -> _Report:
    """The report that `target`'s action writes of `cell`, the cells that the
    layout of `package`'s top module drew, whose spec and pool it reads in
    `readings` (signoff/readings.py), on `pdk`, which answers `hazard`, the
    field of
    `Signoff` that the action holds, `poly_currents` or `narrow_poly`, in
    `answers`, its catalogue filled from Ledare's estimates of the check's
    figures (`check_estimates.filled`): how many shapes of poly the cell
    has (`poly_shapes`), and each net's runs of poly that carry a DC
    current at the DC states that the spec declares, which `readings` give
    at each condition (`conditions`), against the hazard's figures;
    without what the target lists, which its test reads. Reported as
    unchecked: a PDK that answers the hazard unchecked; of a cell with
    poly, a block without a spec or a spec that declares no DC state and no
    activity, and a figure of the hazard that the PDK answers unchecked. A
    cell without poly measures nothing.
    What kept it from measuring (a use without a lifetime, or that the
    electromigration check's limits don't cover, which then simulates
    nothing; an answer without what the check reads; current that the
    network can't carry as drawn) is the report's `error`."""
    report = _Report(cell=package.top, pdk=pdk.name)
    answer = getattr(answers.answers, hazard)
    pool_measuring.declare(report, readings)
    report.poly_shapes = poly_shapes(cell)
    report.unchecked = pool_measuring.unchecked(
        report, readings.given, pdk.name, answer, target, report.poly_shapes
    )
    if report.unchecked:
        return report
    report.source = answer.source
    report.guideline = answer.guideline
    try:
        figures.required(answer, hazard, pdk=pdk.name, error=PolyCurrentsError)
        limits = answer.limits
        given = [_figure(limits.figure, FIGURES[hazard], hazard, pdk.name)]
        if hazard == NARROW:
            given.append(_figure(limits.drop, DROP, hazard, pdk.name))
        reasons = [g for g in given if isinstance(g, str)]
        if reasons:
            report.unchecked = f"{pdk.name} gives no figure of it: {reasons[0]}"
            return report
        figure, *drop = [float(g) for g in given]
        poly = resistances(answers.answers.poly_resistance, pdk.name)
        report.poly_typical_ohms = poly["typical"]
        report.poly_high_ohms = poly["high"]
        report.poly_low_ohms = poly["low"]
        if not report.poly_shapes:
            # Nothing at risk, and so nothing to read or simulate, once the
            # answer is one that the check can hold.
            return report
        report.states.extend(readings.states)
        report.activities.extend(readings.activities)
        if report.activities:
            report.activities_unchecked = ACTIVITIES_UNCHECKED
        if not report.states:
            # Nothing that the check reads, and so nothing to simulate.
            return report
        tech = Tech(pdk)
        least_um = tech.layer(POLY).min_width_nm / 1000 if hazard == NARROW else 0.0
        report.least_um = least_um
        report.drop_limit_mv = drop[0] if drop else 0.0
        conditions = readings.conditions(tech, target)
        report.conditions = described(conditions)
        measured = readings.currents()
        states = {
            at: found
            for at, found in measured.items()
            if at.state in report.states and not isinstance(found, Waveforms)
        }
        runs, problems = measure_poly(
            Flat.of(cell, package), package, tech, states, poly
        )
        if problems:
            raise PolyCurrentsError("\n".join(problems))
        report.nets.extend(held(runs, hazard, figure, least_um, report.drop_limit_mv))
        record_estimated(report, answers, hazard)
    except (*pool_measuring.ERRORS, FingerError, PolyCurrentsError) as error:
        # What the block's use, its layout, its circuit or the PDK's answer
        # gives the check that it can't take (`pool_measuring.ERRORS`).
        del report.nets[:]
        del report.estimated[:]
        report.error = str(error)
    return report


def record_estimated(
    report: _Report, answers: check_estimates.Filled[signoff_pb2.Signoff], hazard: str
) -> None:
    """Records in `report` each of Ledare's estimates that filled a figure of
    `hazard`'s answer, each of which holds every net, with how many nets it
    held."""
    for fill in answers.of(hazard):
        report.estimated.append(fill.words(len(report.nets)))
