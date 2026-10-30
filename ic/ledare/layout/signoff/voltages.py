"""The voltage check (ic/ledare/docs/proposals/signoff.md, "Safe operating
voltages"): the voltages across each device's terminals, at its use's
supplies, against the figures of the PDK's answer to the hazard
(`Signoff.voltages`, `VoltageFigures` in ic/ledare/pdk/pdk.proto), which are
limits for a device's life (GF180MCU's) or the range where its models are
valid (SKY130's), as their `kind` says. In two parts, the cheaper first:

1. The use's highest supply against each class of the block's devices
   (`supply_findings`). At DC, no node of a circuit of MOSFETs, resistors and
   capacitors rises above its highest voltage source or falls below its
   lowest, as every element's current flows from its higher terminal to its
   lower; so the highest supply bounds every DC terminal voltage of a block
   that its bench drives from the supplies, whatever its sizes, without a
   simulation: every figure of a class but the body's forward bias, the
   least of which holds it.
2. Each device's terminals at each DC state that the block's spec declares
   (`terminal_findings`), at every condition of the electromigration check's
   pool, which simulates them with the block's schematic under test, at the
   use's temperature and supplies, every MOSFET corner with every passive
   corner: its last stage holds each device at its terminals' voltages, which
   its bench keeps (ic/ledare/layout/electromigration/simulation.py's
   `voltages`), so that the check simulates nothing of its own. It adds what
   part 1 can't bound: the bodies' forward bias, and a bench that drives an
   input beyond the supplies. Each device's worst of each of its quantities
   (`QUANTITIES`), each a magnitude, against its class's figure.

A value meets its figure within the tolerance of the operating point that
gave it (`tolerance`): each quantity is the difference of two terminals'
voltages, each converged to the `Op`'s reltol of itself and its vntol, so
that a node at a supply that meets a figure exactly, as 3.63 V across a
gate on GF180MCU, meets it however the solution falls within them. The
activities' transients are signoff.md's step
7, which the report names as unchecked. The schematic's voltages, not the
layout's: at DC the wiring, whose resistances are passive too, moves a node
only by its drop, within part 1's bound.

The report (`VoltagesReport`, voltages_report.proto) says what ran: the
figures' kind and source, the conditions, the use's highest supply, the DC
states read and the activities left out, and every item measured, by its
name in `known_violations` (`item`): a device and a quantity, "M3: V_GS",
a placed block's device by its instance's path, "X1:M3: V_GS" (`device`),
or a class and its supply, "core: supply"; and what the spec declares and
refuses, which the test holds the target's opt-out to. The test's verdict is
voltages_reading.py's, a library apart, which no action's program contains;
the action's program is voltages_main.py.
"""

from __future__ import annotations

import math
from collections.abc import Callable, Mapping, Sequence
from typing import Any

from ic.ledare import units_pb2
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import operating_point
from ic.ledare.layout.electromigration.entering import At
from ic.ledare.layout.electromigration.shapes import ElectromigrationError
from ic.ledare.layout.electromigration.simulation import (
    Voltages,
    conditions_of,
    declared,
    described,
)
from ic.ledare.layout.signoff import voltages_report_pb2
from ic.ledare.layout.tech import Tech, TechError
from ic.ledare.pdk import pdk_pb2
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.requirements import RequirementError
from ic.ledare.sim.simulator import STATIC_RELTOL, VNTOL
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import (
    Spec,
    activities,
    dc_states,
    no_activity_reason,
    no_operating_point_reason,
)

# A MOSFET's quantities, in the order that the report lists them, each with
# the figure of its class's polarity (`TerminalVoltages`) that holds it: the
# gate to each other terminal, the drain to the source, and each body
# junction's forward and reverse bias, at the source and at the drain.
MOSFET = {
    "V_GS": "gate_source",
    "V_GD": "gate_drain",
    "V_GB": "gate_body",
    "V_DS": "drain_source",
    "forward V_SB": "forward_bias",
    "forward V_DB": "forward_bias",
    "reverse V_SB": "reverse_bias",
    "reverse V_DB": "reverse_bias",
}

# A resistor's or a capacitor's, across its terminals a and b, and the
# figure of its class (`PassiveVoltages`).
PASSIVE = {"V_AB": "across"}

# A class's item of part 1: its figures against the use's highest supply.
SUPPLY = "supply"

QUANTITIES = (*MOSFET, *PASSIVE, SUPPLY)

# The figures that the highest supply bounds: all but the bodies' forward
# bias, a fraction of a volt, which nodes within the supplies keep below
# the supply alone, so that only part 2's states hold it.
_BOUNDED = ("gate_source", "gate_drain", "gate_body", "drain_source", "reverse_bias")

# Why the activities go unchecked, until signoff.md's step 7 reads their
# transients.
ACTIVITIES_UNCHECKED = (
    "their transients aren't read yet: not built (signoff.md, step 7)"
)

# The kinds of PDK device, by the field of `Device.kind`, as the report
# names them.
_PASSIVES = {"pdk_resistor": "resistor", "pdk_capacitor": "capacitor"}


class VoltagesError(ValueError):
    """A descriptor or a circuit that the check can't hold to its figures."""


def item(name: str, quantity: str) -> str:
    """How `known_violations` names a quantity of a device or of a class, as
    a failure of the check names it, so that an author copies it: "M3:
    V_GS", "core: supply"."""
    return f"{name}: {quantity}"


def kind(device: circuit_pb2.Device) -> str:
    """ "nmos", "pmos", "resistor" or "capacitor"."""
    which = device.WhichOneof("kind")
    if which == "mosfet":
        return "nmos" if device.mosfet.polarity == circuit_pb2.NMOS else "pmos"
    if which in _PASSIVES:
        return _PASSIVES[which]
    raise VoltagesError(f"{device.name} is no PDK device, which the check holds")


def device_class(device: circuit_pb2.Device) -> str:
    """The class that the PDK resolved `device`'s cell from."""
    which = device.WhichOneof("kind")
    if which == "mosfet":
        return device.mosfet.device_class
    if which == "pdk_resistor":
        return device.pdk_resistor.device_class
    if which == "pdk_capacitor":
        return device.pdk_capacitor.device_class
    raise VoltagesError(f"{device.name} is no PDK device, which the check holds")


# Each quantity as the difference of two terminals' voltages, the first's
# minus the second's: a magnitude for the gate's and the drain's, and, of a
# junction's bias, that difference of an NMOS, its negation of a PMOS, so
# that the forward bias is how far the body is above a terminal of an NMOS,
# below one of a PMOS.
_TERMINALS = {
    "V_GS": ("g", "s"),
    "V_GD": ("g", "d"),
    "V_GB": ("g", "b"),
    "V_DS": ("d", "s"),
    "forward V_SB": ("b", "s"),
    "forward V_DB": ("b", "d"),
    "reverse V_SB": ("s", "b"),
    "reverse V_DB": ("d", "b"),
    "V_AB": ("a", "b"),
}

# The quantities that hold a magnitude, whatever the sign.
_MAGNITUDES = frozenset({"V_GS", "V_GD", "V_GB", "V_DS", "V_AB"})


def quantities(
    device: circuit_pb2.Device, volts: Mapping[str, float]
) -> dict[str, float]:
    """`device`'s quantities at its terminals' voltages, `volts`, by
    terminal: each a magnitude, in volts, a junction's bias 0 where it is
    biased the other way; in `QUANTITIES`' order."""
    names = MOSFET if device.WhichOneof("kind") == "mosfet" else PASSIVE
    nmos = (
        device.WhichOneof("kind") != "mosfet"
        or device.mosfet.polarity == circuit_pb2.NMOS
    )
    sign = 1.0 if nmos else -1.0
    found: dict[str, float] = {}
    for quantity in names:
        first, second = _TERMINALS[quantity]
        difference = volts[first] - volts[second]
        found[quantity] = (
            abs(difference) if quantity in _MAGNITUDES else max(0.0, sign * difference)
        )
    return found


def tolerances(
    device: circuit_pb2.Device, volts: Mapping[str, float]
) -> dict[str, float]:
    """How far beyond its figure each of `device`'s quantities at `volts`
    may be and still meet it (`tolerance`), by quantity, as `quantities`
    gives them."""
    names = MOSFET if device.WhichOneof("kind") == "mosfet" else PASSIVE
    return {
        quantity: tolerance(
            volts[_TERMINALS[quantity][0]], volts[_TERMINALS[quantity][1]]
        )
        for quantity in names
    }


def _class_figures(
    limits: pdk_pb2.VoltageFigures, of: str, name: str
) -> pdk_pb2.TerminalVoltages | pdk_pb2.PassiveVoltages:
    """The figures of class `name` for a device of kind `of`."""
    if of in ("nmos", "pmos"):
        for mosfets in limits.mosfets:
            if mosfets.device_class == name:
                if not mosfets.HasField(of):
                    break
                return getattr(mosfets, of)
    else:
        for passive in getattr(limits, of + "s"):
            if passive.device_class == name:
                return passive
    raise VoltagesError(
        f"the descriptor gives no voltage figures of class {name}'s {of} "
        "(signoff.voltages)"
    )


def figures(
    limits: pdk_pb2.VoltageFigures, device: circuit_pb2.Device
) -> dict[str, pdk_pb2.VoltageFigure]:
    """The figure that holds each of `device`'s quantities, by quantity."""
    found = _class_figures(limits, kind(device), device_class(device))
    fields = MOSFET if isinstance(found, pdk_pb2.TerminalVoltages) else PASSIVE
    return {quantity: getattr(found, field) for quantity, field in fields.items()}


def tolerance(first_v: float, second_v: float) -> float:
    """How far beyond its figure a difference of two nodes' voltages,
    `first_v` and `second_v`, may be and still meet it, in volts: each
    node's tolerance at the operating point that gave it, the held devices'
    `Op`, which converges a node to its reltol of its voltage and its vntol
    (simulator.py's `STATIC_RELTOL` and `VNTOL`), added, so that a change of
    the analysis's tolerance moves it. Part 1's supply is held as a node at
    it against ground, as it bounds the differences of the states' nodes.
    A transient's values, from step 7, will take their analysis's by the
    same rule."""
    return STATIC_RELTOL * (abs(first_v) + abs(second_v)) + 2 * VNTOL


def held(
    found: voltages_report_pb2.VoltageFinding,
    figure: pdk_pb2.VoltageFigure,
    what: str,
    within_v: float,
) -> None:
    """Holds `found`'s value to `figure`: its limit, their ratio and whether
    it is over it by more than `within_v`, its operating point's tolerance
    (`tolerance`), or why the source gives none. A figure of 0 V (sky130A's
    5 V devices' forward bias) gives a value over it an infinite ratio,
    which no entry's `at_most` accepts. `what` names the figure in an
    error."""
    answer = figure.WhichOneof("figure")
    if answer == "unchecked":
        found.unchecked = figure.unchecked.reason
        return
    if answer != "at_most":
        raise VoltagesError(f"the descriptor gives no figure of {what}, nor why")
    limit = figure.at_most.volts
    found.limit_v = limit
    found.over = found.volts > limit + within_v
    if limit > 0:
        found.ratio = found.volts / limit
    else:
        found.ratio = math.inf if found.over else 0.0


def supply_findings(
    limits: pdk_pb2.VoltageFigures,
    devices: Sequence[circuit_pb2.Device],
    supply_v: float,
) -> list[voltages_report_pb2.VoltageFinding]:
    """Part 1: `supply_v`, the use's highest supply, against each class of
    `devices`, in the descriptor's order: the least of the figures that it
    bounds (`_BOUNDED`, and a passive's across it) of the kinds of device of
    the class that `devices` hold, and the quantities whose figure that is
    (`bound`); unchecked, with the reasons, where the descriptor gives none
    of them."""
    used: dict[tuple[str, str], set[str]] = {}
    for device in devices:
        of = kind(device)
        group = "mosfets" if of in ("nmos", "pmos") else of + "s"
        used.setdefault((group, device_class(device)), set()).add(of)
    found: list[voltages_report_pb2.VoltageFinding] = []
    for group in ("mosfets", "resistors", "capacitors"):
        named = [entry.device_class for entry in getattr(limits, group)]
        stray = sorted(name for g, name in used if g == group and name not in named)
        if stray:
            raise VoltagesError(
                f"the descriptor gives no voltage figures of class "
                f"{', '.join(stray)} (signoff.voltages)"
            )
        for name in named:
            kinds = used.get((group, name))
            if kinds is None:
                continue
            bounded: list[tuple[str, pdk_pb2.VoltageFigure]] = []
            for of in sorted(kinds):
                figures_of = _class_figures(limits, of, name)
                fields = MOSFET if group == "mosfets" else PASSIVE
                bounded += [
                    (quantity, getattr(figures_of, field))
                    for quantity, field in fields.items()
                    if field in _BOUNDED or group != "mosfets"
                ]
            finding = voltages_report_pb2.VoltageFinding(
                item=item(name, SUPPLY),
                device=name,
                device_class=name,
                quantity=SUPPLY,
                volts=supply_v,
            )
            given = [(q, f.at_most.volts) for q, f in bounded if f.HasField("at_most")]
            if not given:
                reasons = sorted({f.unchecked.reason for _, f in bounded})
                finding.unchecked = "; ".join(reasons)
            else:
                least = min(volts for _, volts in given)
                finding.bound.extend(
                    dict.fromkeys(q for q, volts in given if volts == least)
                )
                held(
                    finding,
                    pdk_pb2.VoltageFigure(at_most=units_pb2.Voltage(volts=least)),
                    f"class {name}",
                    tolerance(supply_v, 0.0),
                )
            found.append(finding)
    return found


def device(instances: Sequence[str], name: str) -> str:
    """A device as an item names it: of the block's own module by its
    name, "M3", and of a placed block by the path of its instances, "/"
    between them, and ":", "X1:M3", "X1/X3:M3", as the matching test names
    a placed block's group (decisions/verification.md, "A check's accepted
    shortfalls are entries of `known_violations`, ...")."""
    return f"{'/'.join(instances)}:{name}" if instances else name


def terminal_findings(
    limits: pdk_pb2.VoltageFigures,
    devices: Sequence[tuple[str, Sequence[str], circuit_pb2.Device]],
    states: Mapping[At, Voltages],
) -> list[voltages_report_pb2.VoltageFinding]:
    """Part 2: each of `devices`, by its name in the block's flat netlist,
    which keys its terminals' voltages in `states`, with the path of the
    instances that place it (`operating_point.flat_devices`), each of its
    quantities' worst at `states`, its terminals' voltages at each DC state
    and condition, in their order, the earliest where several are as bad,
    against its class's figure, within that state's tolerance; in the order
    of `devices`, then of `QUANTITIES`, each named as an item names it
    (`device`)."""
    found: list[voltages_report_pb2.VoltageFinding] = []
    for flat, instances, placed in devices:
        named = device(instances, placed.name)
        holding = figures(limits, placed)
        worst: dict[str, tuple[float, float, At]] = {}
        for at, volts in states.items():
            terminals = volts.get(flat)
            if terminals is None:
                raise VoltagesError(
                    f"{at.describe()} gives no voltages of {named}'s terminals"
                )
            within = tolerances(placed, terminals)
            for quantity, value in quantities(placed, terminals).items():
                if quantity not in worst or value > worst[quantity][0]:
                    worst[quantity] = (value, within[quantity], at)
        for quantity, (value, within, at) in worst.items():
            finding = voltages_report_pb2.VoltageFinding(
                item=item(named, quantity),
                device=named,
                device_class=device_class(placed),
                kind=kind(placed),
                quantity=quantity,
                volts=value,
                state=at.state,
                condition=at.condition,
            )
            held(
                finding,
                holding[quantity],
                f"class {finding.device_class}'s {quantity}",
                within,
            )
            found.append(finding)
    return found


def _declare(
    report: voltages_report_pb2.VoltagesReport,
    spec_class: type[Spec[Any, Any]] | None,
) -> None:
    """Records what `spec_class` declares and refuses that the check reads,
    as the electromigration check's report does, by which the test holds
    the target's opt-out; none for a block without a spec."""
    if spec_class is None:
        return
    report.declared.extend(declared(spec_class))
    report.no_operating_point = no_operating_point_reason(spec_class) or ""
    report.no_activity = no_activity_reason(spec_class) or ""


def measure_target(
    cell: str,
    pdk: Pdk,
    spec: Spec[Any, Any] | None,
    target: str,
    read: Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Voltages]],
) -> voltages_report_pb2.VoltagesReport:
    """The report that `target`'s action writes of `cell`, its block's top
    module, whose spec is `spec` (None for a block without one), on `pdk`:
    the use's highest supply against each class of the block's devices,
    and, where the spec declares DC states, each device's terminals there,
    which `read` gives at each condition (`conditions_of`); without what
    the target lists, which its test reads. Reported as unchecked: a block
    without a spec, a spec that declares no DC state and no activity, a PDK
    that answers the hazard unchecked. What kept it from measuring (a use
    without a lifetime, or that the electromigration check's limits don't
    cover, which then simulates nothing; a descriptor whose answer gives no
    figures, or none of a class) is the report's `error`."""
    report = voltages_report_pb2.VoltagesReport(cell=cell, pdk=pdk.name)
    spec_class = type(spec) if spec is not None else None
    _declare(report, spec_class)
    answer = pdk.descriptor.signoff.voltages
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
    report.activities.extend(found.name for found in activities(spec_class))
    if report.activities:
        report.activities_unchecked = ACTIVITIES_UNCHECKED
    try:
        if answer.WhichOneof("answer") != "limits":
            # An answer by a deck, which no deck could give, or none.
            raise VoltagesError(
                f"{pdk.name}'s descriptor answers the voltages by "
                f"{answer.WhichOneof('answer') or 'nothing'}, which the check "
                "can't read: give its figures, or why it has none "
                "(signoff.voltages)"
            )
        conditions = conditions_of(spec, Tech(pdk), target)
        report.conditions = described(conditions)
        report.supply_v = max(condition.vdd for condition in conditions)
        devices = operating_point.flat_devices(spec.dut)
        report.supplies.extend(
            supply_findings(limits, [d for _, _, d in devices], report.supply_v)
        )
        report.states.extend(state.name for state in dc_states(spec_class))
        if report.states:
            report.terminals.extend(
                terminal_findings(limits, devices, read(spec, conditions))
            )
    except (ElectromigrationError, RequirementError, TechError, VoltagesError) as error:
        # What the block's use, its circuit or the PDK's descriptor gives the
        # check that it can't take. Anything else, as the pool's results that
        # aren't the plan's, keeps it from running, and fails the action.
        del report.supplies[:]
        del report.terminals[:]
        report.error = str(error)
    return report
