"""The high-voltage wells' check (ic/ledare/docs/proposals/signoff.md, "Safe
operating voltages", on SKY130's high-voltage wells): every well on a net
above a voltage is covered by a marker, as the PDK's answer to the hazard
states the rule (`Signoff.high_voltage_wells`, `HighVoltageWellRule` in
ic/ledare/pdk/pdk.proto), which its sign-off file gives (`pdk.signoff`):
SKY130's "All nwell connected to voltages greater than 1.8V must be
enclosed by hvi". It reads the drawn cell and the electromigration check's
pool:

- the cell's wells (`wells`): the touching shapes of the rule's layer, flat,
  each a well, on the net of the taps in it (`connectivity`'s rule: an
  n-tap ties the well that it is in to its net), as the cell names it
  (`Nets`), and whether the marker's shapes cover it (`covered`);
- each net's voltage at each DC state that the block's spec declares
  (`net_voltages`), and its highest over each activity's period
  (`net_peaks`), at the conditions of the supply that the rule states
  (`HighVoltageWellRule.supply_scale`, `at_scale`), every MOSFET corner
  with every passive corner, from the pool's last stage, which holds each
  device at its terminals' voltages, and its activity benches, which keep
  them over their periods (signoff.md's step 7a), so that the check
  simulates nothing of its own. The rule's supply, as its voltage names a
  supply's domain, which the supplies' tolerance takes above it: SKY130's
  states its nominal supply, where its 1.8 V wells sit at 1.95 V at 1.083
  of their supply.

A net falls short where its highest voltage is above the rule's, beyond
the tolerance of the analysis that gave it (`tolerance`), and a well on it
isn't covered. A well that no tap ties is an error, as LVS would find its
devices' bodies on no net. The schematic's voltages, not the layout's, as
the voltage check's.

The report (`HighVoltageWellsReport`, high_voltage_wells_report.proto)
says what ran: the rule and its source, the conditions, the DC states and
activities read, and every net that a well is on, by its name in
`known_violations`: the net as the cell names it, "vdd", "X1/mid"; and
what the spec declares and refuses, which the test holds the target's
opt-out to. The test's verdict is high_voltage_wells_reading.py's, a
library apart, which no action's program contains; the action's program is
high_voltage_wells_main.py.
"""

from __future__ import annotations

import math
from collections.abc import Callable, Iterable, Iterator, Mapping, Sequence
from dataclasses import dataclass
from typing import Any

import numpy as np

from ic.ledare.circuit import circuit_pb2, devices
from ic.ledare.layout import operating_point
from ic.ledare.layout.cell import Cell, Nets
from ic.ledare.layout.electromigration.entering import At
from ic.ledare.layout.electromigration.shapes import ElectromigrationError
from ic.ledare.layout.electromigration.simulation import (
    VoltageReadings,
    Voltages,
    VoltageWaveforms,
    conditions_of,
    declared,
    described,
)
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.signoff import high_voltage_wells_report_pb2
from ic.ledare.layout.tech import Tech, TechError
from ic.ledare.pdk import pdk_pb2
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.requirements import RequirementError
from ic.ledare.sim.simulator import STATIC_RELTOL, TRANSIENT_RELTOL, VNTOL
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import (
    Spec,
    activities,
    dc_states,
    no_activity_reason,
    no_operating_point_reason,
)

# The layer of the taps that tie a well to their net, as connectivity.py
# names it on every PDK.
TAP = "tap"


class HighVoltageWellsError(ValueError):
    """A cell or a use that the check can't hold to the rule."""


@dataclass(frozen=True)
class Well:
    """A well: the touching shapes of the rule's layer, flat, where they
    are in the cell, and the net that the taps in it tie it to, as the cell
    names it."""

    rects: tuple[Rect, ...]
    net: str


@dataclass(frozen=True)
class Peak:
    """A net's highest voltage over an activity's period, and how far into
    the period it is, in seconds."""

    volts: float
    into_s: float


def _regions(rects: Sequence[Rect]) -> list[list[int]]:
    """`rects`' indices grouped by touch, transitively, each group in the
    order of its first index, the groups in the order of theirs."""
    parent = list(range(len(rects)))

    def find(i: int) -> int:
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    for i, a in enumerate(rects):
        for j in range(i):
            if a.touches(rects[j]):
                parent[find(i)] = find(j)
    groups: dict[int, list[int]] = {}
    for i in range(len(rects)):
        groups.setdefault(find(i), []).append(i)
    return sorted(groups.values())


def wells(cell: Cell, package: circuit_pb2.Package, layer: str) -> list[Well]:
    """The wells of `cell`, the layout of `package`'s top module, on
    `layer`: its touching shapes and its placed cells', flat, each on the
    net of the taps in it, as the cell names it (`Nets`), in the order of
    their first shape in `Cell.flat`. Raises HighVoltageWellsError for a
    well that no tap ties, or that taps tie to two nets."""
    nets = Nets(cell, package)
    flat = list(cell.flat())
    rects = [shape.rect for _, shape in flat if shape.layer == layer]
    taps = [
        (shape.rect, nets.net(path, shape.net))
        for path, shape in flat
        if shape.layer == TAP and shape.net
    ]
    found: list[Well] = []
    for group in _regions(rects):
        shapes = tuple(rects[i] for i in group)
        tied = sorted(
            {net for tap, net in taps if any(tap.overlaps(r) for r in shapes)}
        )
        corner = Rect.bounding(shapes)
        where = f"({corner.x0 / 1000:g}, {corner.y0 / 1000:g}) um"
        if not tied:
            raise HighVoltageWellsError(
                f"{cell.name}'s {layer} at {where} has no tap, which would tie "
                "it to a net"
            )
        if len(tied) > 1:
            raise HighVoltageWellsError(
                f"{cell.name}'s {layer} at {where} has taps of {', '.join(tied)}"
            )
        found.append(Well(shapes, tied[0]))
    return found


def _minus(rect: Rect, cut: Rect) -> list[Rect]:
    """What of `rect` `cut` leaves, as up to four rectangles."""
    if not rect.overlaps(cut):
        return [rect]
    left: list[Rect] = []
    if rect.x0 < cut.x0:
        left.append(Rect(rect.x0, rect.y0, cut.x0, rect.y1))
    if cut.x1 < rect.x1:
        left.append(Rect(cut.x1, rect.y0, rect.x1, rect.y1))
    x0, x1 = max(rect.x0, cut.x0), min(rect.x1, cut.x1)
    if rect.y0 < cut.y0:
        left.append(Rect(x0, rect.y0, x1, cut.y0))
    if cut.y1 < rect.y1:
        left.append(Rect(x0, cut.y1, x1, rect.y1))
    return left


def covered(well: Well, markers: Iterable[Rect]) -> bool:
    """Whether `markers`, the marker's shapes, cover every shape of
    `well`."""
    left = list(well.rects)
    for marker in markers:
        left = [piece for rect in left for piece in _minus(rect, marker)]
        if not left:
            return True
    return not left


def _on_nets(
    package: circuit_pb2.Package,
    devices_of: Sequence[tuple[str, Sequence[str], circuit_pb2.Device]],
    cell: Cell,
) -> Iterator[tuple[str, str, str]]:
    """Each terminal of `devices_of`, the devices of `package`'s top module
    by their names in its flat netlist (`operating_point.flat_devices`), as
    the net that `cell`, its layout, names it on (`Nets`), the device's
    flat name and the terminal."""
    nets = Nets(cell, package)
    for flat, instances, placed in devices_of:
        path = "/".join(instances)
        for terminal, net in devices.terminals(placed):
            yield nets.net(path, net), flat, terminal


def net_voltages(
    package: circuit_pb2.Package,
    devices_of: Sequence[tuple[str, Sequence[str], circuit_pb2.Device]],
    cell: Cell,
    volts: Voltages,
) -> dict[str, float]:
    """Each net's voltage, as `cell`, the layout of `package`'s top module,
    names it (`Nets`), from `volts`, its devices' terminals' voltages at a
    DC state and condition, by the device's name in the block's flat
    netlist (`operating_point.flat_devices`, `devices_of`) and terminal: a
    net is any terminal's that is on it, as every terminal on a net of the
    held devices is at its voltage."""
    found: dict[str, float] = {}
    for net, flat, terminal in _on_nets(package, devices_of, cell):
        terminals = volts.get(flat)
        if terminals is not None and terminal in terminals:
            found.setdefault(net, terminals[terminal])
    return found


def net_peaks(
    package: circuit_pb2.Package,
    devices_of: Sequence[tuple[str, Sequence[str], circuit_pb2.Device]],
    cell: Cell,
    period: VoltageWaveforms,
) -> dict[str, Peak]:
    """Each net's highest voltage over `period`, its devices' terminals'
    voltages over an activity's period at a condition, as `net_voltages`
    names and reads a net, at the earliest time where it is highest."""
    found: dict[str, Peak] = {}
    for net, flat, terminal in _on_nets(package, devices_of, cell):
        terminals = period.volts.get(flat)
        if net in found or terminals is None or terminal not in terminals:
            continue
        values = terminals[terminal]
        k = int(np.argmax(values))
        found[net] = Peak(float(values[k]), float(period.times[k] - period.times[0]))
    return found


def tolerance(volts: float, reltol: float = STATIC_RELTOL) -> float:
    """How far above the rule's voltage a node's may be and still meet it:
    its tolerance in the analysis that gave it, its `reltol` of its voltage
    and its vntol: at a DC state the held devices' `Op`'s, at a time of an
    activity's period the transient's (simulator.py's `STATIC_RELTOL`,
    `TRANSIENT_RELTOL` and `VNTOL`), as the voltage check holds a node."""
    return reltol * abs(volts) + VNTOL


def _readings(
    net: str,
    states: Mapping[At, Mapping[str, float]],
    periods: Mapping[At, Mapping[str, Peak]],
) -> Iterator[tuple[At, float, float, float | None]]:
    """`net`'s voltage at each DC state and condition of `states`, then its
    highest over each period of `periods`, each with the reltol of the
    analysis that gave it and, over a period, how far into it. Raises
    HighVoltageWellsError for a state or a period that doesn't give it."""
    for at, volts in states.items():
        if net not in volts:
            raise HighVoltageWellsError(
                f"{at.describe()} gives no voltage of {net}, which a well is on"
            )
        yield at, volts[net], STATIC_RELTOL, None
    for at, peaks in periods.items():
        if net not in peaks:
            raise HighVoltageWellsError(
                f"{at.describe()} gives no voltage of {net}, which a well is on"
            )
        yield at, peaks[net].volts, TRANSIENT_RELTOL, peaks[net].into_s


def findings(
    rule: pdk_pb2.HighVoltageWellRule,
    found_wells: Sequence[Well],
    markers: Sequence[Rect],
    states: Mapping[At, Mapping[str, float]],
    periods: Mapping[At, Mapping[str, Peak]],
) -> list[high_voltage_wells_report_pb2.WellFinding]:
    """Each net of `found_wells`, in their order, its highest voltage at
    `states`, each net's voltage at a DC state and condition
    (`net_voltages`), and over `periods`, its highest over an activity's
    period at a condition (`net_peaks`), the earliest where several are as
    high, against `rule`'s voltage, above it where any is beyond it by more
    than its tolerance (`tolerance`), and whether `markers`, the marker's
    shapes, cover its wells. Raises HighVoltageWellsError for a net that a
    state or a period doesn't give."""
    above = rule.above.volts
    by_net: dict[str, list[Well]] = {}
    for well in found_wells:
        by_net.setdefault(well.net, []).append(well)
    found: list[high_voltage_wells_report_pb2.WellFinding] = []
    for net, on in by_net.items():
        finding = high_voltage_wells_report_pb2.WellFinding(
            item=net,
            wells=len(on),
            marked=sum(covered(well, markers) for well in on),
            above_v=above,
        )
        worst: tuple[float, At, float | None] | None = None
        beyond = -math.inf
        for at, volts, reltol, into_s in _readings(net, states, periods):
            if worst is None or volts > worst[0]:
                worst = (volts, at, into_s)
            beyond = max(beyond, volts - tolerance(volts, reltol))
        if worst is not None:
            finding.volts, at, into_s = worst
            finding.state, finding.condition = at.state, at.condition
            if into_s is not None:
                finding.time_s = into_s
            finding.high = beyond > above
        unmarked = [well for well in on if not covered(well, markers)]
        if finding.high and unmarked:
            finding.falls_short = True
            corner = Rect.bounding(unmarked[0].rects)
            finding.x_um, finding.y_um = corner.x0 / 1000, corner.y0 / 1000
        found.append(finding)
    return found


def at_scale(conditions: Sequence[Condition], scale: float) -> list[Condition]:
    """Those of `conditions` at `scale` of the use's nominal supplies."""
    return [
        condition
        for condition in conditions
        if math.isclose(condition.supply_scale, scale, rel_tol=1e-9)
    ]


def _declare(
    report: high_voltage_wells_report_pb2.HighVoltageWellsReport,
    spec_class: type[Spec[Any, Any]] | None,
) -> None:
    """Records what `spec_class` declares and refuses that the check reads,
    as the voltage check's report does; none for a block without a spec."""
    if spec_class is None:
        return
    report.declared.extend(declared(spec_class))
    report.no_operating_point = no_operating_point_reason(spec_class) or ""
    report.no_activity = no_activity_reason(spec_class) or ""


def measure_target(
    cell: Cell,
    package: circuit_pb2.Package,
    pdk: Pdk,
    answer: pdk_pb2.HighVoltageWells,
    spec: Spec[Any, Any] | None,
    target: str,
    read: Callable[[Spec[Any, Any], Sequence[Condition]], VoltageReadings],
) -> high_voltage_wells_report_pb2.HighVoltageWellsReport:
    """The report that `target`'s action writes of `cell`, the layout of
    `package`'s top module, whose spec is `spec` (None for a block without
    one), on `pdk`, which answers the hazard by `answer` (`pdk.signoff`):
    each net that a well is on, its highest voltage at the DC states and
    over the activities' periods that the spec declares, which `read`
    gives at each condition of the pool (`conditions_of`), at those of the
    supply that the rule states, against the rule, and whether the marker
    covers its wells; without what the target lists, which its test reads.
    Reported as unchecked: a block without a spec, a spec that declares no
    DC state and no activity, a PDK that answers the hazard unchecked.
    What kept it from measuring (a use without a lifetime or the rule's
    supply, or that the electromigration check's limits don't cover, which
    then simulates nothing; a rule without a supply; a well that no tap
    ties) is the report's `error`."""
    report = high_voltage_wells_report_pb2.HighVoltageWellsReport(
        cell=package.top, pdk=pdk.name
    )
    spec_class = type(spec) if spec is not None else None
    _declare(report, spec_class)
    if spec is None:
        report.unchecked = f"{target} has no spec"
        return report
    assert spec_class is not None
    if not report.declared:
        report.unchecked = (
            "its spec declares no DC state and no activity: "
            f"{report.no_operating_point}; {report.no_activity}"
        )
        return report
    if answer.WhichOneof("answer") == "unchecked":
        report.unchecked = f"{pdk.name} answers it unchecked: {answer.unchecked.reason}"
        return report
    report.rule.CopyFrom(answer.limits)
    report.source = answer.source
    report.states.extend(state.name for state in dc_states(spec_class))
    report.activities.extend(found.name for found in activities(spec_class))
    try:
        if answer.WhichOneof("answer") != "limits":
            # An answer by a deck, which no deck could give, or none.
            raise HighVoltageWellsError(
                f"{pdk.name} answers the high-voltage wells by "
                f"{answer.WhichOneof('answer') or 'nothing'}, which the check "
                "can't read: give the rule, or why there is none "
                "(signoff.high_voltage_wells)"
            )
        rule = answer.limits
        if rule.supply_scale <= 0:
            raise HighVoltageWellsError(
                f"{pdk.name}'s high-voltage wells' rule states no supply at "
                "which to read a well's net (HighVoltageWellRule.supply_scale)"
            )
        found_wells = wells(cell, package, rule.well)
        markers = [s.rect for _, s in cell.flat() if s.layer == rule.marker]
        states: dict[At, dict[str, float]] = {}
        periods: dict[At, dict[str, Peak]] = {}
        if found_wells:
            # The pool's every condition, as it was planned, of which the
            # check reads those of the rule's supply.
            conditions = conditions_of(spec, Tech(pdk), target)
            at_supply = at_scale(conditions, rule.supply_scale)
            if not at_supply:
                raise HighVoltageWellsError(
                    f"{target}'s use states no supply at {rule.supply_scale:g} "
                    f"of its nominal, at which {pdk.name}'s rule reads its "
                    "wells' nets"
                )
            report.conditions = described(at_supply)
            read_at = {condition.describe() for condition in at_supply}
            devices_of = operating_point.flat_devices(spec.dut)
            readings = read(spec, conditions)
            states = {
                at: net_voltages(package, devices_of, cell, volts)
                for at, volts in readings.states.items()
                if at.condition in read_at
            }
            periods = {
                at: net_peaks(package, devices_of, cell, period)
                for at, period in readings.periods.items()
                if at.condition in read_at
            }
        report.wells.extend(findings(rule, found_wells, markers, states, periods))
    except (
        ElectromigrationError,
        HighVoltageWellsError,
        RequirementError,
        TechError,
    ) as error:
        # What the block's use, its layout or the PDK's answer gives the
        # check that it can't take. Anything else, as the pool's results that
        # aren't the plan's, keeps it from running, and fails the action.
        del report.wells[:]
        report.error = str(error)
    return report
