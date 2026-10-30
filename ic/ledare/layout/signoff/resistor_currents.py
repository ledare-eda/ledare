"""The resistor current check (ic/ledare/docs/proposals/signoff.md,
"Resistor current density"): each resistor's current per um of its width,
at its use's supplies, against the figure of the PDK's answer to the hazard
(`Signoff.resistor_currents`, `ResistorCurrentFigures` in
ic/ledare/pdk/pdk.proto), which its sign-off file gives (`pdk.signoff`):
a limit for a resistor's life (GF180MCU's HRES.11) or the range where its
models are valid (SKY130's res_high_po), as their `kind` says.

It reads the electromigration check's pool, which simulates the block's
schematic under test at the use's temperature and supplies, every MOSFET
corner with every passive corner, which matters here: a resistor at its
low corner draws more. At each DC state that the block's spec declares,
the pool's last stage holds each device at its terminals' voltages and
keeps the current into each terminal (ic/ledare/layout/electromigration/
simulation.py's `prepared`), so that the check simulates nothing of its
own. A resistor's current is the larger magnitude of its two ends'
(`current_a`), its width each strip's times their number (`width_um`);
its worst at the states, against its class's figure, within the tolerance
of the operating point that gave it (`tolerance`). The pool also gives
each activity's currents over its period, but neither PDK's source says
whether its figure is an average, an RMS or a peak, so the report gives
each resistor's peak there unchecked (`TRANSIENTS_UNCHECKED`), the highest
of the three, as no figure holds it.

The report (`ResistorCurrentsReport`, resistor_currents_report.proto) says
what ran: the figures' kind and source, the conditions, the DC states read
and the activities, and every resistor measured, by its name in
`known_violations` (`items.device`): "R1", a placed block's by its
instances' path, "X1:R1"; and what the spec declares and refuses, which the
test holds the target's opt-out to, as the voltage check's. The test's
verdict is resistor_currents_reading.py's, a library apart, which no
action's program contains; the action's program is
resistor_currents_main.py.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from typing import Any

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import operating_point
from ic.ledare.layout.electromigration.entering import At, Measured, Waveforms
from ic.ledare.layout.electromigration.shapes import ElectromigrationError
from ic.ledare.layout.electromigration.simulation import (
    conditions_of,
    declared,
    described,
)
from ic.ledare.layout.signoff import items, resistor_currents_report_pb2
from ic.ledare.layout.tech import Tech, TechError
from ic.ledare.pdk import pdk_pb2
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.requirements import RequirementError
from ic.ledare.sim.simulator import STATIC_RELTOL
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import (
    Spec,
    activities,
    dc_states,
    no_activity_reason,
    no_operating_point_reason,
)

# Why no figure holds the activities' currents, which the report gives
# unchecked.
TRANSIENTS_UNCHECKED = (
    "no figure holds them: the PDK's source doesn't say whether its figure is "
    "an average, an RMS or a peak, so each resistor's peak is given, the "
    "highest of the three"
)

# A resistor's two ends, as its device names them (`PdkResistor`).
_ENDS = ("a", "b")


class ResistorCurrentsError(ValueError):
    """A descriptor that the check can't hold a resistor to."""


def width_um(resistor: circuit_pb2.PdkResistor) -> float:
    """A resistor's width, in um: each strip's times their number, its
    `multiplier`, as they carry its current side by side."""
    return resistor.width_nm * max(resistor.multiplier, 1) / 1000


def current_a(terminals: Mapping[str, float]) -> float:
    """A resistor's current, in amperes, from the current into each of its
    terminals: the larger magnitude of its two ends', which differ by what
    leaves through its body."""
    return max(abs(terminals[end]) for end in _ENDS)


def tolerance(ma_per_um: float) -> float:
    """How far beyond its figure a current per um may be and still meet it:
    the operating point's reltol of itself (simulator.py's
    `STATIC_RELTOL`), as the held devices' `Op` converges each current
    to it."""
    return STATIC_RELTOL * abs(ma_per_um)


def figure(
    limits: pdk_pb2.ResistorCurrentFigures, device_class: str
) -> pdk_pb2.ResistorCurrentFigure:
    """The figure of resistor class `device_class`. Raises
    ResistorCurrentsError where the descriptor gives none, nor why."""
    for found in limits.resistors:
        if found.device_class == device_class:
            if found.WhichOneof("figure") is None:
                break
            return found
    raise ResistorCurrentsError(
        f"the PDK gives no resistor current figure of class {device_class}, "
        "nor why (signoff.resistor_currents)"
    )


def held(
    found: resistor_currents_report_pb2.ResistorCurrentFinding,
    holding: pdk_pb2.ResistorCurrentFigure,
) -> None:
    """Holds `found`'s worst current per um to `holding`, its class's
    figure: its limit, their ratio and whether it is over it by more than
    the tolerance (`tolerance`), or why the source gives none."""
    if holding.WhichOneof("figure") == "unchecked":
        found.unchecked = holding.unchecked.reason
        return
    limit = holding.at_most_ma_per_um
    found.limit_ma_per_um = limit
    found.ratio = found.ma_per_um / limit if limit > 0 else 0.0
    found.over = found.ma_per_um > limit + tolerance(found.ma_per_um)


def resistors(
    dut_devices: Sequence[tuple[str, Sequence[str], circuit_pb2.Device]],
) -> list[tuple[str, str, circuit_pb2.Device]]:
    """The PDK resistors of `dut_devices` (`operating_point.flat_devices`),
    each by its name in the block's flat netlist and as an item names it,
    "R1", "X1:R1" (`items.device`), in their order."""
    return [
        (flat, items.device(instances, placed.name), placed)
        for flat, instances, placed in dut_devices
        if placed.WhichOneof("kind") == "pdk_resistor"
    ]


def _finding(
    item: str, placed: circuit_pb2.Device, amperes: float, at: At
) -> resistor_currents_report_pb2.ResistorCurrentFinding:
    width = width_um(placed.pdk_resistor)
    ma = amperes * 1e3
    return resistor_currents_report_pb2.ResistorCurrentFinding(
        item=item,
        device_class=placed.pdk_resistor.device_class,
        width_um=width,
        ma=ma,
        ma_per_um=ma / width,
        state=at.state,
        condition=at.condition,
    )


def state_findings(
    limits: pdk_pb2.ResistorCurrentFigures,
    devices: Sequence[tuple[str, Sequence[str], circuit_pb2.Device]],
    states: Mapping[At, Mapping[str, Mapping[str, float]]],
) -> list[resistor_currents_report_pb2.ResistorCurrentFinding]:
    """Each resistor of `devices` (`operating_point.flat_devices`), its worst
    current per um at `states`, the current into each terminal of each
    device at each DC state and condition, by the device's name in the
    block's flat netlist, in their order, the earliest where several are as
    bad, against its class's figure; in the order of `devices`."""
    found: list[resistor_currents_report_pb2.ResistorCurrentFinding] = []
    for flat, item, placed in resistors(devices):
        holding = figure(limits, placed.pdk_resistor.device_class)
        worst: tuple[float, At] | None = None
        for at, currents in states.items():
            terminals = currents.get(flat)
            if terminals is None:
                raise ResistorCurrentsError(
                    f"{at.describe()} gives no currents of {item}'s terminals"
                )
            amperes = current_a(terminals)
            if worst is None or amperes > worst[0]:
                worst = (amperes, at)
        if worst is None:
            continue
        finding = _finding(item, placed, *worst)
        held(finding, holding)
        found.append(finding)
    return found


def transient_findings(
    devices: Sequence[tuple[str, Sequence[str], circuit_pb2.Device]],
    periods: Mapping[At, Waveforms],
) -> list[resistor_currents_report_pb2.ResistorCurrentFinding]:
    """Each resistor of `devices`, its peak current per um over `periods`,
    the activities' at each condition, unchecked, as no figure holds it
    (`TRANSIENTS_UNCHECKED`); in the order of `devices`."""
    found: list[resistor_currents_report_pb2.ResistorCurrentFinding] = []
    for flat, item, placed in resistors(devices):
        worst: tuple[float, At] | None = None
        for at, period in periods.items():
            terminals = period.currents.get(flat)
            if terminals is None:
                raise ResistorCurrentsError(
                    f"{at.describe()} gives no currents of {item}'s terminals"
                )
            amperes = max(float(abs(terminals[end]).max()) for end in _ENDS)
            if worst is None or amperes > worst[0]:
                worst = (amperes, at)
        if worst is None:
            continue
        finding = _finding(item, placed, *worst)
        finding.unchecked = TRANSIENTS_UNCHECKED
        found.append(finding)
    return found


def _declare(
    report: resistor_currents_report_pb2.ResistorCurrentsReport,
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
    cell: str,
    pdk: Pdk,
    answer: pdk_pb2.ResistorCurrents,
    spec: Spec[Any, Any] | None,
    target: str,
    read: Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Measured]],
) -> resistor_currents_report_pb2.ResistorCurrentsReport:
    """The report that `target`'s action writes of `cell`, its block's top
    module, whose spec is `spec` (None for a block without one), on `pdk`,
    which answers the hazard by `answer` (`pdk.signoff`): each resistor's
    worst current per um at the DC states that the spec declares, and its
    peak over the activities' periods, which `read` gives at each condition
    (`conditions_of`); without what the target lists, which its test reads.
    Reported as unchecked: a block without a spec, a spec that declares no
    DC state and no activity, a PDK that answers the hazard unchecked. What
    kept it from measuring (a use without a lifetime, or that the
    electromigration check's limits don't cover, which then simulates
    nothing; a descriptor without a class's figure) is the report's
    `error`."""
    report = resistor_currents_report_pb2.ResistorCurrentsReport(
        cell=cell, pdk=pdk.name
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
    limits = answer.limits
    report.kind = limits.kind
    report.source = answer.source
    report.states.extend(state.name for state in dc_states(spec_class))
    report.activities.extend(found.name for found in activities(spec_class))
    if report.activities:
        report.transients_unchecked = TRANSIENTS_UNCHECKED
    try:
        if answer.WhichOneof("answer") != "limits":
            # An answer by a deck, which no deck could give, or none.
            raise ResistorCurrentsError(
                f"{pdk.name} answers the resistor currents by "
                f"{answer.WhichOneof('answer') or 'nothing'}, which the check "
                "can't read: give their figures, or why there are none "
                "(signoff.resistor_currents)"
            )
        devices = operating_point.flat_devices(spec.dut)
        if not resistors(devices):
            # Nothing to measure, and so nothing to simulate.
            return report
        conditions = conditions_of(spec, Tech(pdk), target)
        report.conditions = described(conditions)
        measured = read(spec, conditions)
        states = {
            at: found for at, found in measured.items() if at.state in report.states
        }
        periods = {
            at: found
            for at, found in measured.items()
            if at.state in report.activities and isinstance(found, Waveforms)
        }
        if report.states:
            report.resistors.extend(
                state_findings(
                    limits,
                    devices,
                    {
                        at: found
                        for at, found in states.items()
                        if not isinstance(found, Waveforms)
                    },
                )
            )
        if report.activities:
            report.transients.extend(transient_findings(devices, periods))
    except (
        ElectromigrationError,
        RequirementError,
        ResistorCurrentsError,
        TechError,
    ) as error:
        # What the block's use, its circuit or the PDK's answer gives the
        # check that it can't take. Anything else, as the pool's results that
        # aren't the plan's, keeps it from running, and fails the action.
        del report.resistors[:]
        del report.transients[:]
        report.error = str(error)
    return report
