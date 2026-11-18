"""The resistor current check (docs/proposals/done/signoff.md,
"Resistor current density"): each resistor's current per um of its width, at
its use's supplies, against the figure of the PDK's answer to the hazard
(`Signoff.resistor_currents`, `ResistorCurrentFigures` in
ledare/pdk/signoff.proto), which its sign-off file gives
(`signoff.load`): a limit for a resistor's life (GF180MCU's HRES.11) or the
range where its models are valid (SKY130's res_high_po), as their `kind`
says. The same code holds the current that the PDK prefers, a guideline with
a figure of the same message (`Signoff.preferred_resistor_currents`,
SKY130's "preferred use" of res_high_po), a check of its own with its own
action and test, which `measure_target` is given the hazard of.

It reads the electromigration check's pool, which simulates the block's
schematic under test at the use's temperature and supplies, every MOSFET
corner with every passive corner, which matters here: a resistor at its
low corner draws more. At each DC state that the block's spec declares,
the pool's last stage holds each device at its terminals' voltages and
keeps the current into each terminal (ledare/signoff/electromigration/
simulation.py's `prepared`), so that the check simulates nothing of its
own. A resistor's current is the larger magnitude of its two ends'
(`current_a`), its width each strip's times their number (`width_um`);
its worst at the states, against its class's figure, within the tolerance
of the operating point that gave it (`held`). The pool also gives
each activity's currents over its period, but neither PDK's source says
whether its figure is an average, an RMS or a peak, so the report gives
each resistor's peak there unchecked (`TRANSIENTS_UNCHECKED`), the highest
of the three, as no figure holds it.

The report (`ResistorCurrentsReport`, resistor_currents_report.proto) says
what ran: the figures' kind and source, the conditions, the DC states read
and the activities, how many resistors the block has, at every level, and
every resistor measured, by its name in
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

from ledare.circuit import circuit_pb2
from ledare.layout.tech import Tech
from ledare.pdk import figures, signoff_pb2
from ledare.pdk.pdk import Pdk
from ledare.quantity import quantity
from ledare.signoff import holding, items, pool_measuring
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Measured, Waveforms
from ledare.signoff.electromigration.simulation import conditions_of, described
from ledare.signoff.holding import MA_PER_UM, tolerance
from ledare.signoff.resistor_currents import resistor_currents_report_pb2
from ledare.signoff.symmetry import operating_point
from ledare.sim.tolerances import STATIC_RELTOL
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec, activities, dc_states

# Why no figure holds the activities' currents, which the report gives
# unchecked.
TRANSIENTS_UNCHECKED = (
    "no figure holds them: the PDK's source doesn't say whether its figure is "
    "an average, an RMS or a peak, so each resistor's peak is given, the "
    "highest of the three"
)

# What the check holds, its field of `Device.kind`: a block without one has
# nothing at risk.
RESISTOR = "pdk_resistor"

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


def figure(
    limits: signoff_pb2.ResistorCurrentFigures, device_class: str, hazard: str
) -> signoff_pb2.ResistorCurrentFigure:
    """The figure of resistor class `device_class` in `limits`, the PDK's
    answer to `hazard`, the field of `Signoff` that the check holds. Raises
    ResistorCurrentsError where the answer gives none, nor why, naming the
    hazard."""
    for found in limits.resistors:
        if found.device_class == device_class:
            if found.WhichOneof("figure") is None:
                break
            return found
    raise ResistorCurrentsError(
        f"the PDK gives no figure of resistor class {device_class}, nor why "
        f"(signoff.{hazard})"
    )


def held(
    found: resistor_currents_report_pb2.ResistorCurrentFinding,
    class_figure: signoff_pb2.ResistorCurrentFigure,
) -> None:
    """Holds `found`'s worst current per um to `class_figure`, its class's
    figure: its limit, their ratio and whether it is over it by more than
    its tolerance, the operating point's reltol of itself (tolerances.py's
    `STATIC_RELTOL`), as the held devices' `Op` converges each current to it
    (`holding.held`), or why the source gives none."""
    if class_figure.WhichOneof("figure") == "unchecked":
        found.unchecked = class_figure.unchecked.reason
        return
    value = found.ma_per_um
    beyond = value - tolerance(STATIC_RELTOL, MA_PER_UM, value)
    limit = quantity.value_in(class_figure.at_most, "mA/um")
    holds = holding.held(value, limit, beyond)
    found.limit_ma_per_um = holds.limit
    found.ratio = holds.ratio
    found.over = holds.over


def resistors(
    dut_devices: Sequence[tuple[str, Sequence[str], circuit_pb2.Device]],
) -> list[tuple[str, str, circuit_pb2.Device]]:
    """The PDK resistors of `dut_devices` (`operating_point.flat_devices`),
    each by its name in the block's flat netlist and as an item names it,
    "R1", "X1:R1" (`items.device`), in their order."""
    return [
        (flat, items.device(instances, placed.name), placed)
        for flat, instances, placed in dut_devices
        if placed.WhichOneof("kind") == RESISTOR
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
    limits: signoff_pb2.ResistorCurrentFigures,
    devices: Sequence[tuple[str, Sequence[str], circuit_pb2.Device]],
    states: Mapping[At, Mapping[str, Mapping[str, float]]],
    hazard: str,
) -> list[resistor_currents_report_pb2.ResistorCurrentFinding]:
    """Each resistor of `devices` (`operating_point.flat_devices`), its worst
    current per um at `states`, the current into each terminal of each
    device at each DC state and condition, by the device's name in the
    block's flat netlist, in their order, the earliest where several are as
    bad, against its class's figure in `limits`, the PDK's answer to
    `hazard`; in the order of `devices`."""
    found: list[resistor_currents_report_pb2.ResistorCurrentFinding] = []
    for flat, item, placed in resistors(devices):
        class_figure = figure(limits, placed.pdk_resistor.device_class, hazard)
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
        held(finding, class_figure)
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


def measure_target(
    package: circuit_pb2.Package,
    pdk: Pdk,
    hazard: str,
    answer: signoff_pb2.ResistorCurrents,
    spec: Spec[Any, Any] | None,
    target: str,
    read: Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Measured]],
) -> resistor_currents_report_pb2.ResistorCurrentsReport:
    """The report that `target`'s action writes of the circuit `package`,
    whose spec is `spec` (None for a block without one), on `pdk`, which
    answers `hazard`, the field of `Signoff` that the action holds,
    `resistor_currents` or `preferred_resistor_currents`, by `answer`
    (`signoff.load`), and whether it is a guideline: how many resistors it
    has, at every level, and each one's worst current per um at the DC
    states that the spec declares, and its peak over the activities'
    periods, which `read` gives at each condition (`conditions_of`);
    without what the target lists, which its test reads. Reported as
    unchecked: a PDK that answers the hazard unchecked, and, of a block
    with a resistor, a block without a spec or a spec that declares no DC
    state and no activity. A block without a resistor measures nothing.
    What kept it from measuring (a use without a lifetime, or that the
    electromigration check's limits don't cover, which then simulates
    nothing; a descriptor without a class's figure) is the report's
    `error`."""
    report = resistor_currents_report_pb2.ResistorCurrentsReport(
        cell=package.top, pdk=pdk.name
    )
    spec_class = type(spec) if spec is not None else None
    pool_measuring.declare(report, spec_class)
    report.resistor_count = pool_measuring.count(package, (RESISTOR,))
    report.unchecked = pool_measuring.unchecked(
        report, spec, pdk.name, answer, target, report.resistor_count
    )
    if report.unchecked:
        return report
    limits = answer.limits
    report.kind = limits.kind
    report.source = answer.source
    report.guideline = answer.guideline
    try:
        figures.required(answer, hazard, pdk=pdk.name, error=ResistorCurrentsError)
        if not report.resistor_count:
            # Nothing at risk, and so nothing to read or simulate, once the
            # answer is one that the check can hold.
            return report
        assert spec is not None and spec_class is not None
        report.states.extend(state.name for state in dc_states(spec_class))
        report.activities.extend(found.name for found in activities(spec_class))
        if report.activities:
            report.transients_unchecked = TRANSIENTS_UNCHECKED
        devices = operating_point.flat_devices(spec.dut)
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
                    hazard,
                )
            )
        if report.activities:
            report.transients.extend(transient_findings(devices, periods))
    except (*pool_measuring.ERRORS, ResistorCurrentsError) as error:
        # What the block's use, its circuit or the PDK's answer gives the
        # check that it can't take (`pool_measuring.ERRORS`).
        del report.resistors[:]
        del report.transients[:]
        report.error = str(error)
    return report
