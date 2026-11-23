"""The voltage check (docs/proposals/done/signoff.md, "Safe
operating voltages"): the voltages across each device's terminals, at its
use's supplies, against the figures of the PDK's answer to the hazard
(`Pdk.signoff.voltages`, `VoltageFigures` in ledare/pdk/pdk.proto), which
are limits for a device's life (GF180MCU's) or the range where its models
are valid (SKY130's), as their `kind` says. In two parts, the cheaper first:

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
   its bench keeps (ledare/signoff/electromigration/simulation.py's
   `voltages`), so that the check simulates nothing of its own. It adds what
   part 1 can't bound: the bodies' forward bias, and a bench that drives an
   input beyond the supplies. Each device's worst of each of its quantities
   (`QUANTITIES`), each a magnitude, against its class's figure.
3. Each device's terminals at every time of the period that each activity's
   transient ends with (`transient_findings`), at the same conditions, from
   the same pool, whose transient of the activity's testbench saves each
   terminal's voltage beside its current: where a node leaves its supplies,
   a gate's driver's overshoot, a comparator's kickback, a node coupled
   through a capacitor. Each quantity's worst over every time, held to the
   figure that holds it at DC (proposals/done/signoff.md, decision 7), and,
   of one over it, the longest time in a period that it stays past it
   (`time_past`), by which, with its value beyond its tolerance, its test
   holds it to a block's own figure for its class's transients where the
   block gives one (decisions/verification.md, "A block may hold its
   devices' transients to a figure of its own, ...").

A value meets its figure within the tolerance of the analysis that gave it
(`holding.tolerance`, in volts): each quantity is the difference of
two terminals' voltages, each converged to the analysis's reltol of itself
and its vntol, the `Op`'s at a DC state and the transient's at each of its
times, so that a node at a supply that meets a figure exactly, as 3.63 V
across a gate on GF180MCU, meets it however the solution falls within them.
The schematic's voltages, not the layout's: at DC the wiring, whose
resistances are passive too, moves a node only by its drop, within part 1's
bound; in a transient the schematic has its devices' capacitances and its
capacitors, not the wiring's (proposals/done/signoff.md, "The schematic's
voltages, not the layout's").

The report (`VoltagesReport`, voltages_report.proto) says what ran: the
figures' kind and each finding's PDK sources, the conditions, the use's
highest supply, the DC states and the activities read, and every item measured, by its name in
`known_violations` (`item`), how many of the PDK's devices the block has,
at every level: a device and a quantity, "M3: V_GS", a placed
block's device by its instance's path, "X1:M3: V_GS" (`items.device`), or a
class and its supply, "core: supply", a device's with the nodes that may put it
where it is worst, each a terminal's net beyond the supplies, with how far
beyond (`_causes`), named in the block's terms, "fn", "X1:mid" (`placed`);
and what the spec declares and refuses. The action's program is
voltages_main.py.
"""

from __future__ import annotations

import math
from collections.abc import Callable, Mapping, Sequence
from typing import Any, NamedTuple, assert_never

import numpy as np
import numpy.typing as npt

from ledare.circuit import circuit_pb2
from ledare.circuit import devices as circuit_devices
from ledare.circuit import intents as circuit_intents
from ledare.layout.tech import Tech
from ledare.pdk import check_estimates, pdk_pb2
from ledare.pdk.figures import required
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic.schematic import Block
from ledare.signoff import holding, items, pool_measuring
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.simulation import (
    VoltageReadings,
    Voltages,
    VoltageWaveforms,
    conditions_of,
    described,
)
from ledare.signoff.holding import VOLTS, tolerance
from ledare.signoff.symmetry import operating_point
from ledare.signoff.voltages import voltages_report_pb2
from ledare.sim.tolerances import STATIC_RELTOL, TRANSIENT_RELTOL
from ledare.spec.conditions import SUPPLY_BOUNDED, Condition
from ledare.spec.spec import Spec, activities, dc_states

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

# The hazard, its field of `Signoff`.
HAZARD = "voltages"

# A resistor's or a capacitor's, across its terminals a and b, and the
# figure of its class (`PassiveVoltages`).
PASSIVE = {"V_AB": "across"}

# A diode's, across its anode a and its cathode c, either way, and the
# figure of its class (`PassiveVoltages`).
DIODE = {"V_AC": "across"}

# A class's item of part 1: its figures against the use's highest supply.
SUPPLY = "supply"

QUANTITIES = (*MOSFET, *PASSIVE, *DIODE, SUPPLY)

# What the check holds, the PDK's devices, by their fields of `Device.kind`:
# a block without one has nothing at risk.
DEVICES = tuple(k for k, facts in circuit_devices.KINDS.items() if not facts.ideal)


class VoltagesError(ValueError):
    """A descriptor or a circuit that the check can't hold to its figures."""


def item(name: str, quantity: str) -> str:
    """How `known_violations` names a quantity of a device or of a class, as
    a failure of the check names it, so that an author copies it: "M3:
    V_GS", "core: supply"."""
    return f"{name}: {quantity}"


def kind(device: circuit_pb2.Device) -> str:
    """ "nmos", "pmos", "resistor", "capacitor" or "diode"."""
    which = circuit_devices.which(device)
    match which:
        case "mosfet":
            return "nmos" if device.mosfet.polarity == circuit_pb2.NMOS else "pmos"
        case "pdk_resistor":
            return "resistor"
        case "pdk_capacitor":
            return "capacitor"
        case "pdk_diode":
            return "diode"
        case (
            "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
            | None
        ):
            raise VoltagesError(
                f"{device.name} is no PDK device, which the check holds"
            )
        case _:
            assert_never(which)


def device_class(device: circuit_pb2.Device) -> str:
    """The class that the PDK resolved `device`'s cell from."""
    which = circuit_devices.which(device)
    match which:
        case "mosfet":
            return device.mosfet.device_class
        case "pdk_resistor":
            return device.pdk_resistor.device_class
        case "pdk_capacitor":
            return device.pdk_capacitor.device_class
        case "pdk_diode":
            return device.pdk_diode.device_class
        case (
            "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
            | None
        ):
            raise VoltagesError(
                f"{device.name} is no PDK device, which the check holds"
            )
        case _:
            assert_never(which)


class Placed(NamedTuple):
    """A device of the block, as the check holds it: by its name in the
    block's flat netlist (`flat`), which keys its terminals' voltages in the
    pool's readings, with the path of the instances that place it
    (`instances`), () for a device of the block's own module, ("X1", "X3")
    for one of X3 in X1, and each of its terminals' nets in the block's
    terms, by terminal (`nets`, as `placed` names them)."""

    flat: str
    instances: tuple[str, ...]
    device: circuit_pb2.Device
    nets: Mapping[str, str]


def placed(dut: Block) -> list[Placed]:
    """Each device of `dut`, at every level of its hierarchy, in the order
    of `operating_point.flat_devices`, with each of its terminals' nets
    named as an item names a device (`items.device`), by the outermost
    module that has it: a net of `dut`'s own module, a port's among them,
    by its name, "fn"; a net inside a placed block that no port of it
    carries out, by the path of its instances, "X1:mid", "X1/X3:mid"; and a
    net that a port carries out, by the name that the module that places
    the block gives it, so that a node has one name whichever devices it
    joins. It walks the hierarchy as `operating_point._walk` does, rather
    than having `flat_devices` return the nets, as an edit of
    signoff/symmetry/operating_point.py would rerun every pool's planning
    and every check
    whose program holds it."""
    modules = {module.name: module for module in dut.package.modules}
    nets: dict[tuple[tuple[str, ...], str], dict[str, str]] = {}

    def walk(
        module: circuit_pb2.Module,
        instances: tuple[str, ...],
        outer: Mapping[str, str],
    ) -> None:
        """The nets of the devices of `module`, placed by `instances` in
        `dut`, whose ports' nets are named `outer`."""

        def named(net: str) -> str:
            return outer[net] if net in outer else items.device(instances, net)

        for device in module.netlist.devices:
            nets[instances, device.name] = {
                terminal: named(net)
                for terminal, net in circuit_devices.terminals(device)
            }
        for inner in module.netlist.instances:
            walk(
                modules[inner.module],
                (*instances, inner.name),
                {c.port: named(c.net) for c in inner.connections},
            )

    walk(modules[dut.name], (), {})
    return [
        Placed(flat, instances, device, nets[instances, device.name])
        for flat, instances, device in operating_point.flat_devices(dut)
    ]


# The quantity of a body junction's forward bias at each terminal that a
# statement may name (`ForwardBiased`).
_JUNCTIONS = {"d": "forward V_DB", "s": "forward V_SB"}


def forward_biased(dut: Block) -> dict[str, str]:
    """The junctions that `dut`'s modules state their circuits may
    forward-bias (`ForwardBiased`), at every level of its hierarchy, each by
    its item, "M3: forward V_DB", "X1:M3: forward V_SB", with why: a placed
    block's statement is its own, about its own devices, wherever it is
    placed."""
    modules = {module.name: module for module in dut.package.modules}
    found: dict[str, str] = {}

    def walk(module: circuit_pb2.Module, instances: tuple[str, ...]) -> None:
        for (device, terminal), why in circuit_intents.forward_biased(module).items():
            found[item(items.device(instances, device), _JUNCTIONS[terminal])] = why
        for inner in module.netlist.instances:
            walk(modules[inner.module], (*instances, inner.name))

    walk(modules[dut.name], ())
    return found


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
    "V_AC": ("a", "c"),
}

# The quantities that hold a magnitude, whatever the sign.
_MAGNITUDES = frozenset({"V_GS", "V_GD", "V_GB", "V_DS", "V_AB", "V_AC"})


def _quantities(of: circuit_devices.Kind, name: str) -> dict[str, str]:
    """The quantities of device `name`, of kind `of`, each with the field of
    its class's figures that holds it."""
    match of:
        case "mosfet":
            return MOSFET
        case "pdk_resistor" | "pdk_capacitor":
            return PASSIVE
        case "pdk_diode":
            return DIODE
        case (
            "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
        ):
            raise VoltagesError(f"{name} is no PDK device, which the check holds")
        case _:
            assert_never(of)


def _figures_field(of: circuit_devices.Kind) -> str | None:
    """The field of `VoltageFigures` (pdk.proto) of the figures of the
    classes of a device of kind `of`; None for a kind that the check doesn't
    hold."""
    return circuit_devices.KINDS[of].voltage_figures


def _supply_bounds(of: circuit_devices.Kind, field: str) -> bool:
    """Whether the use's highest supply bounds the figure `field` of the
    class of a device of kind `of`: of a MOSFET's, those of
    `SUPPLY_BOUNDED`, and every figure of a passive's or a diode's."""
    match of:
        case "mosfet":
            return field in SUPPLY_BOUNDED
        case "pdk_resistor" | "pdk_capacitor" | "pdk_diode":
            return True
        case (
            "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
        ):
            return False
        case _:
            assert_never(of)


# A terminal's voltage at each time of a period, in volts; at a DC state, a
# series of one time.
Series = npt.NDArray[np.float64]


def series_quantities(
    device: circuit_pb2.Device, volts: Mapping[str, Series]
) -> dict[str, Series]:
    """`device`'s quantities at each time, given its terminals' voltages
    there, `volts`, by terminal: each a magnitude, in volts, a junction's
    bias 0 where it is biased the other way; in `QUANTITIES`' order."""
    names = _quantities(circuit_devices.kind(device), device.name)
    nmos = (
        device.WhichOneof("kind") != "mosfet"
        or device.mosfet.polarity == circuit_pb2.NMOS
    )
    sign = 1.0 if nmos else -1.0
    found: dict[str, Series] = {}
    for quantity in names:
        first, second = _TERMINALS[quantity]
        difference = volts[first] - volts[second]
        found[quantity] = (
            np.abs(difference)
            if quantity in _MAGNITUDES
            else np.maximum(0.0, sign * difference)
        )
    return found


def quantities(
    device: circuit_pb2.Device, volts: Mapping[str, float]
) -> dict[str, float]:
    """`device`'s quantities at its terminals' voltages, `volts`, by
    terminal, as `series_quantities` gives them at a time."""
    return {
        quantity: float(value[0])
        for quantity, value in series_quantities(
            device, {terminal: np.array([v]) for terminal, v in volts.items()}
        ).items()
    }


def tolerances(
    device: circuit_pb2.Device, volts: Mapping[str, Series], reltol: float
) -> dict[str, Series]:
    """How far beyond its figure each of `device`'s quantities may be at
    each time and still meet it, given its terminals' voltages there,
    `volts`, converged to `reltol`, by quantity, as `series_quantities`
    gives them: each the difference of two nodes' voltages, within both's
    tolerances (`holding.tolerance`)."""
    names = _quantities(circuit_devices.kind(device), device.name)
    return {
        quantity: tolerance(
            reltol,
            VOLTS,
            volts[_TERMINALS[quantity][0]],
            volts[_TERMINALS[quantity][1]],
        )
        for quantity in names
    }


def causing_terminals(
    quantity: str, volts: Mapping[str, Series], supply_v: float, reltol: float
) -> tuple[npt.NDArray[np.bool_], npt.NDArray[np.bool_]]:
    """At each time, whether each of the two terminals whose difference
    `quantity` is (`_TERMINALS`, the first's mask, then the second's) puts
    it where it is, given their voltages there, `volts`, by terminal,
    converged to `reltol`, at a condition whose supply is `supply_v`: a
    terminal does where it stands beyond the supplies, above `supply_v` or
    below 0 V, by more than its tolerance, `reltol` of its voltage and
    vntol, as a node kicked past a rail does, and, where the other does
    too, is as far beyond as the other, within both's tolerances; neither
    does where neither stands beyond them, as the supplies then span the
    quantity."""
    first, second = (volts[terminal] for terminal in _TERMINALS[quantity])
    out_first = np.maximum(first - supply_v, -first)
    out_second = np.maximum(second - supply_v, -second)
    within_first = tolerance(reltol, VOLTS, first)
    within_second = tolerance(reltol, VOLTS, second)
    beyond_first = out_first > within_first
    beyond_second = out_second > within_second
    return (
        beyond_first
        & (~beyond_second | (out_first + within_first >= out_second - within_second)),
        beyond_second
        & (~beyond_first | (out_second + within_second >= out_first - within_first)),
    )


# What `_findings` keeps of a device at a DC state or an activity's period:
# where, its terminals' voltages, each quantity's value and tolerance at each
# time, by quantity, and the terminals that stand beyond the supplies at any
# time, which alone can put a quantity there.
_Read = tuple[
    At, Mapping[str, Series], dict[str, Series], dict[str, Series], frozenset[str]
]


def _outside(
    terminals: Mapping[str, Series], supply_v: float, reltol: float
) -> frozenset[str]:
    """The terminals whose voltages, `terminals`, converged to `reltol`,
    stand beyond the supplies, above `supply_v` or below 0 V, by more than
    their tolerance at any time."""
    return frozenset(
        terminal
        for terminal, v in terminals.items()
        if np.any(np.maximum(v - supply_v, -v) > tolerance(reltol, VOLTS, v))
    )


def _causes(
    device: Placed,
    quantity: str,
    floor: float,
    read: Sequence[_Read],
    supplies: Mapping[str, float],
    reltol: float,
) -> list[voltages_report_pb2.VoltageCause]:
    """The nodes that may put `device`'s `quantity` where it is worst: at
    every time of `read` where the quantity is as bad as its worst within
    both values' tolerances, reaching `floor`, its worst less its tolerance,
    once its own tolerance is added, the net of each terminal that puts it
    there (`causing_terminals`) at the supply of its condition, which
    `supplies` keys by the condition's description; each with the most that
    it stood beyond its rail at those times and its voltage there, by
    name, choosing none of them."""
    pair = _TERMINALS[quantity]
    furthest: dict[str, tuple[float, float]] = {}
    for at, terminals, values, within, outside in read:
        if outside.isdisjoint(pair):
            continue
        near = values[quantity] + within[quantity] >= floor
        if not near.any():
            continue
        supply_v = supplies[at.condition]
        volts = {terminal: terminals[terminal][near] for terminal in pair}
        for terminal, puts in zip(
            pair, causing_terminals(quantity, volts, supply_v, reltol), strict=True
        ):
            there = volts[terminal][puts]
            if not there.size:
                continue
            out = np.maximum(there - supply_v, -there)
            k = int(np.argmax(out))
            node = device.nets[terminal]
            if node not in furthest or out[k] > furthest[node][0]:
                furthest[node] = (float(out[k]), float(there[k]))
    return [
        voltages_report_pb2.VoltageCause(node=node, beyond_v=out, volts=volts)
        for node, (out, volts) in sorted(furthest.items())
    ]


def time_past(times: Series, excess: Series) -> float:
    """The time, in seconds, at which `excess`, a quantity less its tolerance
    and its figure at each of `times`, is above 0: linear between the
    times, as a waveform is between a transient's times
    (signoff/electromigration/entering.py's `period`), each excursion
    summed."""
    first, second = excess[:-1], excess[1:]
    steps = np.diff(times)
    within = (first > 0) & (second > 0)
    crossing = (first > 0) != (second > 0)
    span = np.abs(first) + np.abs(second)
    share = np.divide(
        np.maximum(first, second), span, out=np.zeros_like(span), where=crossing
    )
    whole = np.where(within, steps, 0.0)
    return float(np.sum(whole + np.where(crossing, steps * share, 0.0)))


def _class_figures(
    limits: pdk_pb2.VoltageFigures, which: circuit_devices.Kind, of: str, name: str
) -> pdk_pb2.TerminalVoltages | pdk_pb2.PassiveVoltages:
    """The figures of class `name` for a device of the circuit's kind
    `which`, of kind `of` as the report names it (`kind`): a MOSFET's of
    its polarity."""
    field = _figures_field(which)
    match which:
        case "mosfet":
            for mosfets in limits.mosfets:
                if mosfets.device_class == name:
                    if not mosfets.HasField(of):
                        break
                    return getattr(mosfets, of)
        case "pdk_resistor" | "pdk_capacitor" | "pdk_diode":
            assert field is not None
            for passive in getattr(limits, field):
                if passive.device_class == name:
                    return passive
        case (
            "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
        ):
            pass
        case _:
            assert_never(which)
    raise VoltagesError(
        f"the descriptor gives no voltage figures of class {name}'s {of} "
        "(signoff.voltages)"
    )


def figures(
    limits: pdk_pb2.VoltageFigures, device: circuit_pb2.Device
) -> dict[str, pdk_pb2.VoltageFigure]:
    """The figure that holds each of `device`'s quantities, by quantity."""
    of = kind(device)
    which = circuit_devices.kind(device)
    found = _class_figures(limits, which, of, device_class(device))
    return {
        quantity: getattr(found, field)
        for quantity, field in _quantities(which, device.name).items()
    }


def held(
    found: voltages_report_pb2.VoltageFinding,
    figure: pdk_pb2.VoltageFigure,
    what: str,
    beyond_v: float,
    source: str = "",
) -> None:
    """Holds `found`'s value to `figure`: its limit, their ratio and whether
    it is over it, where `beyond_v`, the most that the value is beyond its
    tolerance at any time, is beyond the limit (`holding.held`), or
    why the source gives none. `what` names the figure in an error. A
    published figure records its own source or the default `source`;
    unchecked figures record no source."""
    answer = figure.WhichOneof("figure")
    if answer == "unchecked":
        found.unchecked = figure.unchecked.reason
        return
    if answer != "at_most":
        raise VoltagesError(f"the descriptor gives no figure of {what}, nor why")
    if origin := figure.source or source:
        found.sources.append(origin)
    holds = holding.held(found.volts, value_in(figure.at_most, "V"), beyond_v)
    found.beyond_v = beyond_v
    found.limit_v = holds.limit
    found.ratio = holds.ratio
    found.over = holds.over


def supply_findings(
    limits: pdk_pb2.VoltageFigures,
    devices: Sequence[circuit_pb2.Device],
    supply_v: float,
    source: str = "",
) -> list[voltages_report_pb2.VoltageFinding]:
    """Part 1: `supply_v`, the use's highest supply, against each class of
    `devices`, in the descriptor's order: the least of the figures that it
    bounds (`SUPPLY_BOUNDED`, all but the bodies' forward bias, which only
    part 2's states hold, and a passive's across it) of the kinds of device
    of the class that `devices` hold, and the quantities whose figure that
    is (`bound`); unchecked, with the reasons, where the descriptor gives
    none of them. Its sources are those of the least figures alone, each
    figure's own source or the default `source`."""
    # The kinds of device of each class, as the report names them, with the
    # circuit's, by the field of the class's figures and the class.
    used: dict[tuple[str | None, str], dict[str, circuit_devices.Kind]] = {}
    for device in devices:
        of = kind(device)
        which = circuit_devices.kind(device)
        used.setdefault((_figures_field(which), device_class(device)), {})[of] = which
    found: list[voltages_report_pb2.VoltageFinding] = []
    groups = [_figures_field(k) for k in DEVICES]
    for group in dict.fromkeys(g for g in groups if g is not None):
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
            for of, which in sorted(kinds.items()):
                figures_of = _class_figures(limits, which, of, name)
                fields = _quantities(which, name)
                bounded += [
                    (quantity, getattr(figures_of, field))
                    for quantity, field in fields.items()
                    if _supply_bounds(which, field)
                ]
            finding = voltages_report_pb2.VoltageFinding(
                item=item(name, SUPPLY),
                device=name,
                device_class=name,
                quantity=SUPPLY,
                volts=supply_v,
            )
            given = [
                (q, value_in(f.at_most, "V"))
                for q, f in bounded
                if f.HasField("at_most")
            ]
            if not given:
                reasons = sorted({f.unchecked.reason for _, f in bounded})
                finding.unchecked = "; ".join(reasons)
            else:
                least = min(volts for _, volts in given)
                finding.bound.extend(
                    dict.fromkeys(q for q, volts in given if volts == least)
                )
                # The supply is held as a node at it against ground, as it
                # bounds the differences of the states' nodes.
                held(
                    finding,
                    pdk_pb2.VoltageFigure(at_most=Quantity(value=least, unit="V")),
                    f"class {name}",
                    supply_v - tolerance(STATIC_RELTOL, VOLTS, supply_v, 0.0),
                )
                finding.sources.extend(
                    dict.fromkeys(
                        f.source or source
                        for _, f in bounded
                        if f.HasField("at_most")
                        and value_in(f.at_most, "V") == least
                        and (f.source or source)
                    )
                )
            found.append(finding)
    return found


def _findings(
    limits: pdk_pb2.VoltageFigures,
    devices: Sequence[Placed],
    readings: Mapping[At, VoltageWaveforms],
    supplies: Mapping[str, float],
    reltol: float,
    timed: bool,
    source: str = "",
) -> list[voltages_report_pb2.VoltageFinding]:
    """Each of `devices` (`placed`), whose terminals' voltages `readings`
    keys by its name in the block's flat netlist: each of its quantities'
    worst over every time of `readings`, in their order, the earliest where
    several are as bad, at the earliest time where it is, against its
    class's figure, over it where it is beyond the figure by more than its
    tolerance, at `reltol`, at any time (`tolerances`), which needn't be the
    worst's, with the nodes that may put it there (`_causes`), by the supply
    of each condition, which `supplies` keys by the condition's
    description; in the order of `devices`, then of `QUANTITIES`, each
    named as an item names it (`items.device`), and, where `timed`, with how
    far into its period it is worst and, of one over its figure, the longest
    time in a period that it stays beyond it by more than its tolerance
    (`time_past`), as a fraction of the period, the earliest where several
    are as long. A finding records its figure's own source or the default
    `source`; the caller clears it where an estimate supplies the figure."""
    found: list[voltages_report_pb2.VoltageFinding] = []
    for device in devices:
        named = items.device(device.instances, device.device.name)
        holding_figures = figures(limits, device.device)
        read: list[_Read] = []
        worst: dict[str, tuple[float, float, At, float]] = {}
        beyond: dict[str, float] = {}
        # Of a period, each quantity's longest time past its figure, as a
        # fraction of its period, in seconds, and where.
        past: dict[str, tuple[float, float, At]] = {}
        for at, reading in readings.items():
            terminals = reading.volts.get(device.flat)
            if terminals is None:
                raise VoltagesError(
                    f"{at.describe()} gives no voltages of {named}'s terminals"
                )
            values = series_quantities(device.device, terminals)
            within = tolerances(device.device, terminals, reltol)
            read.append(
                (
                    at,
                    terminals,
                    values,
                    within,
                    _outside(terminals, supplies[at.condition], reltol),
                )
            )
            for quantity, series in values.items():
                k = int(np.argmax(series))
                if quantity not in worst or series[k] > worst[quantity][0]:
                    worst[quantity] = (
                        float(series[k]),
                        float(within[quantity][k]),
                        at,
                        float(reading.times[k] - reading.times[0]),
                    )
                most = float(np.max(series - within[quantity]))
                beyond[quantity] = max(beyond.get(quantity, -math.inf), most)
                figure = holding_figures[quantity]
                if timed and figure.HasField("at_most"):
                    seconds = time_past(
                        reading.times,
                        series - within[quantity] - value_in(figure.at_most, "V"),
                    )
                    fraction = seconds / float(reading.times[-1] - reading.times[0])
                    if quantity not in past or fraction > past[quantity][0]:
                        past[quantity] = (fraction, seconds, at)
        for quantity, (value, tolerance_v, at, into) in worst.items():
            finding = voltages_report_pb2.VoltageFinding(
                item=item(named, quantity),
                device=named,
                device_class=device_class(device.device),
                kind=kind(device.device),
                quantity=quantity,
                volts=value,
                state=at.state,
                condition=at.condition,
                causes=_causes(
                    device, quantity, value - tolerance_v, read, supplies, reltol
                ),
            )
            if timed:
                finding.time_s = into
            held(
                finding,
                holding_figures[quantity],
                f"class {finding.device_class}'s {quantity}",
                beyond[quantity],
                source,
            )
            if finding.over and quantity in past:
                fraction, seconds, where = past[quantity]
                finding.past.CopyFrom(
                    voltages_report_pb2.TimePast(
                        fraction=fraction,
                        seconds=seconds,
                        state=where.state,
                        condition=where.condition,
                    )
                )
            found.append(finding)
    return found


def terminal_findings(
    limits: pdk_pb2.VoltageFigures,
    devices: Sequence[Placed],
    states: Mapping[At, Voltages],
    supplies: Mapping[str, float],
    source: str = "",
) -> list[voltages_report_pb2.VoltageFinding]:
    """Part 2: each of `devices`, as `_findings` takes them, each of its
    quantities' worst at `states`, its terminals' voltages at each DC state
    and condition, each a series of one time, within the held devices'
    `Op`'s tolerance, with the nodes that may put it there, at the supply of
    each condition, `supplies`."""
    return _findings(
        limits,
        devices,
        {
            at: VoltageWaveforms(
                np.zeros(1),
                {
                    name: {terminal: np.array([v]) for terminal, v in volts.items()}
                    for name, volts in state.items()
                },
            )
            for at, state in states.items()
        },
        supplies,
        STATIC_RELTOL,
        timed=False,
        source=source,
    )


def transient_findings(
    limits: pdk_pb2.VoltageFigures,
    devices: Sequence[Placed],
    periods: Mapping[At, VoltageWaveforms],
    supplies: Mapping[str, float],
    source: str = "",
) -> list[voltages_report_pb2.VoltageFinding]:
    """Part 3: each of `devices`, as `_findings` takes them, each of its
    quantities' worst over every time of `periods`, its terminals' voltages
    over the period of each activity at each condition, against the figure
    that holds it at DC, within the transient's tolerance at each time, with
    how far into the period it is worst, the nodes that may put it there, at
    the supply of each condition, `supplies`, and, of one over its figure,
    how long it stays past it (`time_past`)."""
    return _findings(
        limits, devices, periods, supplies, TRANSIENT_RELTOL, timed=True, source=source
    )


class Measured(NamedTuple):
    """What the check measures of a block's devices (`measure_devices`), as
    its report keeps them: part 1's findings (`VoltagesReport.supplies`),
    part 2's (`terminals`) and part 3's (`transients`)."""

    supplies: list[voltages_report_pb2.VoltageFinding]
    terminals: list[voltages_report_pb2.VoltageFinding]
    transients: list[voltages_report_pb2.VoltageFinding]


def measure_devices(
    own: pdk_pb2.VoltageFigures,
    limits: pdk_pb2.VoltageFigures,
    devices: Sequence[Placed],
    read: Callable[[], VoltageReadings],
    supply_v: float,
    supplies: Mapping[str, float],
    source: str = "",
) -> Measured:
    """Parts 1 to 3 of `devices` (`placed`), at the conditions whose
    supplies `supplies` keys by their descriptions: first the use's highest
    supply, `supply_v`, against each class of them, held to the PDK's own
    figures, `own`, alone, as the cap of a test's supplies is
    (`supply_findings`), which needs no reading, so that a descriptor
    without a class's figures fails before `read` is called; then, from
    what `read` gives, each device's terminals at the DC states
    (`terminal_findings`) and over the activities' periods
    (`transient_findings`), held to `limits`, the PDK's with what it leaves
    out filled from Ledare's estimates, none of either where it gives none.
    A published figure records its own source or `source`. The check's
    action measures a block so, reading the pool (`measure_target`), and
    the conformance test its fixture."""
    found = supply_findings(own, [d.device for d in devices], supply_v, source)
    readings = read()
    return Measured(
        found,
        terminal_findings(limits, devices, readings.states, supplies, source)
        if readings.states
        else [],
        transient_findings(limits, devices, readings.periods, supplies, source)
        if readings.periods
        else [],
    )


# What the check reads of the pool at its conditions: each DC state's
# voltages, and each activity's over its period.
Read = Callable[[Spec[Any, Any], Sequence[Condition]], VoltageReadings]


# The polarity of the MOSFET whose source and drain junction with its body
# a diode's junction is: an NMOS's are N+ in the substrate, a PMOS's P+ in
# an n-well; either way the diode's anode is the P side, so that its
# forward bias, its anode above its cathode, is the junction's.
_JUNCTION_POLARITIES = {
    pdk_pb2.DiodeClass.N_IN_SUBSTRATE: "nmos",
    pdk_pb2.DiodeClass.P_IN_NWELL: "pmos",
}

# The field of a MOSFET's figures that holds a body junction's forward bias.
FORWARD_BIAS = "forward_bias"


def junction(pdk: Pdk, diode_class: str) -> tuple[str, str]:
    """The class and polarity of the MOSFET whose junction with its body is
    `diode_class`'s own (`DiodeClass.junction_class` and `junction`), as
    the check's figures are keyed: ("core", "nmos"). Raises VoltagesError
    for a class that `pdk`'s descriptor doesn't have, or whose junction it
    doesn't say."""
    for found in pdk.descriptor.diode_classes:
        if found.name != diode_class:
            continue
        mosfets = {c.name for c in pdk.descriptor.device_classes}
        if found.junction not in _JUNCTION_POLARITIES:
            raise VoltagesError(
                f"{pdk.name}'s diode class {diode_class} states no junction "
                "(DiodeClass.junction)"
            )
        if found.junction_class not in mosfets:
            raise VoltagesError(
                f"{pdk.name}'s diode class {diode_class} names no device class "
                f"whose junction its own is (DiodeClass.junction_class: "
                f"{found.junction_class!r})"
            )
        return found.junction_class, _JUNCTION_POLARITIES[found.junction]
    raise VoltagesError(f"{pdk.name} has no diode class {diode_class}")


def junction_key(found: tuple[str, str]) -> str:
    """A junction as a figure of the check is keyed, and an override names
    it: "core: nmos"."""
    return ": ".join(found)


def junction_diodes(pdk: Pdk, devices: Sequence[Placed]) -> dict[str, int]:
    """How many of `devices` are diodes of each junction, by its key
    (`junction_key`)."""
    found: dict[str, int] = {}
    for placed_device in devices:
        if kind(placed_device.device) == "diode":
            key = junction_key(junction(pdk, device_class(placed_device.device)))
            found[key] = found.get(key, 0) + 1
    return found


def held_by(
    fill: check_estimates.Fill, found: Sequence[voltages_report_pb2.VoltageFinding]
) -> int:
    """How many of `found` the figure that `fill` filled holds: a class's
    and polarity's ("core: pmos"), or a passive class's ("poly_high"),
    figure of a quantity ("gate_body")."""
    return sum(_holds(fill, f) for f in found)


def _holds(
    fill: check_estimates.Fill, found: voltages_report_pb2.VoltageFinding
) -> bool:
    """Whether the figure that `fill` filled holds `found`."""
    device_class, _, polarity = fill.figure.partition(": ")
    return (
        found.device_class == device_class
        and (not polarity or found.kind == polarity)
        and {**MOSFET, **PASSIVE, **DIODE}.get(found.quantity) == fill.field
    )


def measure_target(
    package: circuit_pb2.Package,
    pdk: Pdk,
    spec: Spec[Any, Any] | None,
    target: str,
    read: Read,
    filled: check_estimates.Filled[pdk_pb2.DescriptorSignoff] | None = None,
) -> voltages_report_pb2.VoltagesReport:
    """The report that `target`'s action writes of the circuit `package`,
    whose spec is `spec` (None for a block without one), on `pdk`: how many
    of the PDK's devices it has, at every level, the use's highest supply
    against each class of them, and each device's terminals at each DC
    state and over each activity's period that the spec declares, which
    `read` gives at each condition (`conditions_of`); without what the
    target lists, which its test reads. Reported as unchecked: a PDK that
    answers the hazard unchecked, and, of a block with a device, a block
    without a spec or a spec that declares no DC state and no activity. A
    block without a device measures nothing. What kept it from measuring
    (a use without a lifetime, or that the electromigration check's limits
    don't cover, which then simulates nothing; a descriptor whose answer
    gives no figures, or none of a class) is the report's `error`. The figures are the PDK's descriptor's,
    with what it leaves out filled from Ledare's estimates where `filled`
    gives them (check_estimates.py), which hold each device; the use's
    highest supply is held to the PDK's alone, as the cap of a test's
    supplies is, and the report names each estimate that held a device
    (`estimated`)."""
    report = voltages_report_pb2.VoltagesReport(cell=package.top, pdk=pdk.name)
    spec_class = type(spec) if spec is not None else None
    pool_measuring.declare(report, spec_class)
    own = pdk.descriptor.signoff.voltages
    answer = own if filled is None else filled.answers.voltages
    report.device_count = pool_measuring.count(package, DEVICES)
    # Keep every estimate's quantity/class metadata even when no
    # measurement can run, so a stale decline or override has a scope.
    fills = filled.of(HAZARD) if filled is not None else []
    report.estimated.extend(fill.words(0) for fill in fills)
    report.unchecked = pool_measuring.unchecked(
        report, spec, pdk.name, answer, target, report.device_count
    )
    if report.unchecked:
        return report
    limits = answer.limits
    report.kind = limits.kind
    report.source = answer.source
    try:
        required(answer, "voltages", pdk=pdk.name, error=VoltagesError)
        if not report.device_count:
            # Nothing at risk, and so nothing to read or simulate, once the
            # answer is one that the check can hold.
            return report
        assert spec is not None and spec_class is not None
        report.activities.extend(found.name for found in activities(spec_class))
        conditions = conditions_of(spec, Tech(pdk), target)
        report.conditions = described(conditions)
        report.supply_v = max(condition.vdd for condition in conditions)
        devices = placed(spec.dut)
        declared = spec

        def pool() -> VoltageReadings:
            """The pool's readings, the DC states read recorded first, once
            the use's supply is held against each class of the devices."""
            report.states.extend(state.name for state in dc_states(type(declared)))
            return read(declared, conditions)

        found = measure_devices(
            own.limits,
            limits,
            devices,
            pool,
            report.supply_v,
            {condition.describe(): condition.vdd for condition in conditions},
            own.source,
        )
        report.supplies.extend(found.supplies)
        report.terminals.extend(found.terminals)
        report.transients.extend(found.transients)
        measured = [*report.terminals, *report.transients]
        # On a PDK that marks a diffusion that its circuit may forward-bias
        # (GF180MCU's Latchup_MK, 14.3), the block's statements of its
        # junctions; elsewhere the figure is no latch-up rule's, which a
        # statement doesn't answer.
        if pdk.descriptor.layout.latchup_mark:
            report.latchup_marked = True
            report.forward_biased.extend(
                voltages_report_pb2.ForwardBiasStatement(item=name, why=why)
                for name, why in sorted(forward_biased(spec.dut).items())
            )
        diodes = junction_diodes(pdk, devices)
        for fill, words in zip(fills, report.estimated, strict=True):
            words.held = held_by(fill, measured)
            for finding in measured:
                if _holds(fill, finding):
                    finding.estimate = words.estimate
                    finding.ClearField("sources")
            if fill.field == FORWARD_BIAS and diodes.get(fill.figure):
                report.junction_diodes.add(
                    estimate=words.estimate,
                    figure=fill.figure,
                    diodes=diodes[fill.figure],
                )
        # The value beyond its tolerance is kept where an estimate holds
        # the finding, and of a finding over its figure over a period, as
        # only those does a test hold again: to a block's own figure in the
        # estimate's place, or to its own figure for its class's transients
        # in place of the one that holds them at DC.
        report.source = "; ".join(
            dict.fromkeys(
                source
                for finding in [*report.supplies, *measured]
                for source in finding.sources
            )
        )
        for finding in [*report.supplies, *measured]:
            if not finding.estimate and not finding.HasField("past"):
                finding.ClearField("beyond_v")
    except (*pool_measuring.ERRORS, VoltagesError) as error:
        # What the block's use, its circuit or the PDK's descriptor gives the
        # check that it can't take (`pool_measuring.ERRORS`).
        del report.supplies[:]
        del report.terminals[:]
        del report.transients[:]
        for estimate in report.estimated:
            estimate.held = 0
        del report.junction_diodes[:]
        del report.forward_biased[:]
        report.error = str(error)
    return report
