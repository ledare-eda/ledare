"""The hot carrier check (proposals/done/pdk_rules.md, G21): each MOSFET at its
class's least channel length, against the figures of the PDK's answer to
the hazard (`Signoff.hot_carriers`, `HotCarrierFigures` in
ledare/pdk/signoff.proto), a guideline, which its sign-off file gives
(`signoff.load`), filled from Ledare's estimates where it leaves a figure
out (`check_estimates.filled`), as GF180MCU's 14.1.4.1 gives none:

- a: "Use minimum-channel FETs only when necessary": the most |V_DS| at
  which the DC states and the activities give the device a current
  through its channel, against a fraction of its class's most |V_DS| (the
  descriptor's voltage figure, `drain_source`), an item "M3: V_DS";
- e: "Longer than minimum channel length should be used in circuits where
  NMOSFETs are used in bi-directional mode": an NMOS that conducts each
  way, from its drain to its source and back, at a |V_DS| above the same
  fraction, an item "M3: bidirectional", so that a node kicked past a rail,
  which reverses a channel's current at a few tens of mV, doesn't make it
  one;
- b: "For applications where stability of linear region drive current or
  Tran conductance of an NMOSFET is critical and the very same NMOSFET is
  subjected to high drain-to-source voltage during circuit operation,
  longer than minimum channel FETs must be used": a device that a module
  states aging-critical (`AgingCritical` in
  ledare/schematic/intents.py), its block's own or a placed block's
  (`stated`), of either polarity, held as a's, as hot carriers need a
  current through the channel at a high field, an item "M3:
  aging-critical", so that a block that lists a's shortfall where the
  least length is necessary still answers for the stability that it
  states it needs.

A device conducts where the current through its channel is at or above a
floor for each square of it, its width over its length (`squares`), the
`current` figure, in the direction of its V_DS, beyond V_DS's tolerance,
as a channel's current runs from the higher of its drain and source to
the lower. Over an activity's period the current is the model's static
drain current, without the charge currents of the device's capacitances,
which its terminals' currents carry (signoff/channels.py), from a pool of
the
check's own, a transient of each activity at each condition of the
electromigration check's pool; so an off device whose drain and source
swing, and a conducting one whose source charges a capacitance, read as
they conduct. At a DC state, where no charge flows, it is the terminals'
current through the channel, what enters at the drain or the source and
leaves at the other (`through`), from the electromigration check's pool,
with each terminal's voltage (ledare/signoff/electromigration/
simulation.py's `prepared` and `voltages`), as the voltage check reads
them. The schematic's, as the voltage check's are (decisions/
verification.md, "The voltage check").

The report (`HotCarriersReport`, hot_carriers_report.proto) says what
ran: the source, the figures, the conditions, the DC states and the
activities, how many MOSFETs the block has, at every level, and each
MOSFET at its least length, by its name in `known_violations`
(`items.device`), with each finding and, for a block
that gives its own figures, the most |V_DS| at each current that it
conducts each way (`frontier`); the devices that the block states
aging-critical, at their least lengths or longer (`aging_critical`); each
figure that is Ledare's estimate (`estimated`); and what the spec
declares and refuses, which the test holds the target's opt-out to. The
test's verdict is hot_carriers_reading.py's, a library apart, which no
action's program contains; the action's program is hot_carriers_main.py.
"""

from __future__ import annotations

from collections.abc import Callable, Collection, Iterator, Mapping, Sequence
from dataclasses import dataclass
from typing import Any

import numpy as np
import numpy.typing as npt

from ledare.circuit import circuit_pb2
from ledare.circuit import intents as circuit_intents
from ledare.layout.tech import Tech
from ledare.pdk import check_estimates, figures, pdk_pb2, signoff_pb2
from ledare.pdk.pdk import Pdk
from ledare.quantity import quantity
from ledare.signoff import holding, items, pool_measuring
from ledare.signoff.channels import Channels
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Currents
from ledare.signoff.electromigration.simulation import Voltages, conditions_of
from ledare.signoff.holding import VOLTS, tolerance
from ledare.signoff.hot_carriers import hot_carriers_report_pb2
from ledare.signoff.readings import described
from ledare.signoff.symmetry import operating_point
from ledare.sim.tolerances import STATIC_RELTOL, TRANSIENT_RELTOL
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec, activities, dc_states

# The hazard, its field of `Signoff`, which names the check in
# `known_violations` and `unchecked` too.
HAZARD = "hot_carriers"

# What the check holds, its field of `Device.kind`: a block without one has
# nothing at risk.
MOSFET = "mosfet"

# The findings, as an item names each after its device, "M3: V_DS".
DRAIN = "V_DS"
BIDIRECTIONAL = "bidirectional"
AGING_CRITICAL = "aging-critical"

# The figures, by their fields of `HotCarrierFigures`, as an estimate's
# fill names them.
FRACTION = "drain"
CURRENT = "current"

# Each finding's field of `HotCarrierDevice`.
_FIELDS = {
    DRAIN: "drain",
    BIDIRECTIONAL: "bidirectional",
    AGING_CRITICAL: "aging_critical",
}

_Device = hot_carriers_report_pb2.HotCarrierDevice
_Finding = hot_carriers_report_pb2.HotCarrierFinding
_Point = hot_carriers_report_pb2.HotCarrierPoint

# A terminal's current or voltage at each time of a period; at a DC state,
# a series of one time.
Series = npt.NDArray[np.float64]


class HotCarriersError(ValueError):
    """A descriptor, an answer or a circuit that the check can't hold."""


@dataclass(frozen=True)
class Readings:
    """What the check reads at its conditions: of the electromigration
    check's pool, each DC state's currents into each terminal
    (`currents`, as `prepared` gives them) and its terminals' voltages
    (`voltages`); and of its own, each activity's channels over its period
    (`channels`, signoff/channels.py)."""

    currents: Mapping[At, Currents]
    voltages: Mapping[At, Voltages]
    channels: Mapping[At, Channels]


# What the check reads of the pool at the conditions that it gives.
Read = Callable[[Spec[Any, Any], Sequence[Condition]], Readings]


def squares(mosfet: circuit_pb2.Mosfet) -> float:
    """A MOSFET's channel's squares, its width, every finger's and
    multiple's, over its length."""
    width = mosfet.finger_width_nm * max(mosfet.fingers, 1) * max(mosfet.multiplier, 1)
    return width / mosfet.length_nm


def kind(mosfet: circuit_pb2.Mosfet) -> str:
    """ "nmos" or "pmos"."""
    return "nmos" if mosfet.polarity == circuit_pb2.NMOS else "pmos"


def least_nm(pdk: Pdk, mosfet: circuit_pb2.Mosfet) -> int:
    """The least channel length of `mosfet`'s class and polarity, the
    descriptor's. Raises HotCarriersError where it gives none."""
    for found in pdk.descriptor.device_classes:
        if found.name == mosfet.device_class:
            cell = getattr(found, kind(mosfet))
            if cell.min_length_nm > 0:
                return cell.min_length_nm
            break
    raise HotCarriersError(
        f"the descriptor gives no least length of class {mosfet.device_class}'s "
        f"{kind(mosfet)}"
    )


def drain_figure(
    pdk: Pdk, mosfet: circuit_pb2.Mosfet
) -> pdk_pb2.VoltageFigure | pdk_pb2.Unchecked:
    """The most |V_DS| of `mosfet`'s class and polarity, the descriptor's
    voltage figure, or why it gives none."""
    answer = pdk.descriptor.signoff.voltages
    if answer.WhichOneof("answer") == "unchecked":
        return answer.unchecked
    for mosfets in answer.limits.mosfets:
        if mosfets.device_class == mosfet.device_class and mosfets.HasField(
            kind(mosfet)
        ):
            figure = getattr(mosfets, kind(mosfet)).drain_source
            if figure.WhichOneof("figure") == "unchecked":
                return figure.unchecked
            if figure.HasField("at_most"):
                return figure
            break
    raise HotCarriersError(
        f"the descriptor gives no most V_DS of class {mosfet.device_class}'s "
        f"{kind(mosfet)}, nor why (signoff.voltages)"
    )


def through(drain: Series, source: Series) -> Series:
    """The current through a channel at a DC state, from the currents into
    its drain and its source, in amperes: the lesser of the two where one
    enters and the other leaves, positive from the drain to the source, and
    0 where both enter or both leave. At a DC state no charge flows, so it
    is the channel's, within the junctions' and the gate's leakage; over a
    period a capacitance's current would count (signoff/channels.py)."""
    return np.where(
        drain * source < 0,
        np.sign(drain) * np.minimum(np.abs(drain), np.abs(source)),
        0.0,
    )


@dataclass(frozen=True)
class _Period:
    """A device at a DC state or over a period: where, the times (0 at a
    DC state), the current through its channel, positive from its drain to
    its source, its drain's and its source's voltages, and the analysis's
    reltol."""

    at: At
    times: Series
    current: Series
    drain_v: Series
    source_v: Series
    reltol: float


def _periods(
    flat: str, item: str, readings: Readings, states: Sequence[str]
) -> list[_Period]:
    """The device `flat` at each DC state of `states` and over each
    activity's period, at each condition, as `readings` give it. Raises
    HotCarriersError where they give none of it."""
    found: list[_Period] = []
    for at, measured in readings.currents.items():
        if at.state not in states:
            continue
        held = readings.voltages.get(at)
        if held is None:
            raise HotCarriersError(
                f"{at.describe()} gives the currents of {item} but not its voltages"
            )
        currents, volts = measured.get(flat), held.get(flat)
        if currents is None or volts is None:
            raise HotCarriersError(f"{at.describe()} gives no terminals of {item}")
        found.append(
            _Period(
                at,
                np.zeros(1),
                through(np.array([currents["d"]]), np.array([currents["s"]])),
                np.array([volts["d"]]),
                np.array([volts["s"]]),
                STATIC_RELTOL,
            )
        )
    for at, channels in readings.channels.items():
        current, volts = channels.amperes.get(flat), channels.volts.get(flat)
        if current is None or volts is None:
            raise HotCarriersError(f"{at.describe()} gives no channel of {item}")
        found.append(
            _Period(
                at,
                channels.times - channels.times[0],
                current,
                volts["d"],
                volts["s"],
                TRANSIENT_RELTOL,
            )
        )
    return found


def frontier(periods: Sequence[_Period], sign: float) -> list[_Point]:
    """The times at which a device conducts one way, from its drain to its
    source (`sign` 1) or back (-1), in the direction of its V_DS beyond
    its tolerance, each the most |V_DS| beyond its tolerance of all those
    at its current or more: the current falling and the |V_DS| rising from
    one to the next, the earliest where several are as far."""
    points: list[tuple[float, float, float, At, float]] = []
    for period in periods:
        current = sign * period.current
        vds = sign * (period.drain_v - period.source_v)
        within = tolerance(period.reltol, VOLTS, period.drain_v, period.source_v)
        for k in np.flatnonzero((current > 0) & (vds > within)):
            points.append(
                (
                    float(current[k]),
                    float(vds[k]),
                    float(vds[k] - within[k]),
                    period.at,
                    float(period.times[k]),
                )
            )
    points.sort(key=lambda point: -point[0])
    found: list[_Point] = []
    most = -np.inf
    for amperes, volts, beyond, at, time_s in points:
        if beyond > most:
            most = beyond
            found.append(
                _Point(
                    current_ua=amperes * 1e6,
                    volts=volts,
                    beyond_v=beyond,
                    state=at.state,
                    condition=at.condition,
                    time_s=time_s,
                )
            )
    return found


def worst(way: Sequence[_Point], floor_ua: float) -> _Point | None:
    """Of a way's frontier, the most |V_DS| beyond its tolerance at which
    the device conducts at `floor_ua` or above: the last of its points
    there; None where it doesn't conduct so."""
    conducting = [point for point in way if point.current_ua >= floor_ua]
    return conducting[-1] if conducting else None


def held(item: str, point: _Point | None, limit_v: float) -> _Finding:
    """A finding of `item` at `point`, its |V_DS| held to `limit_v`
    (`holding.held`); 0 where there is none."""
    found = _Finding(item=item, limit=limit_v)
    if point is None:
        return found
    holds = holding.held(point.volts, limit_v, point.beyond_v)
    found.value = point.volts
    found.beyond_v = point.beyond_v
    found.ratio = holds.ratio
    found.over = holds.over
    found.current_ua = point.current_ua
    found.state = point.state
    found.condition = point.condition
    found.time_s = point.time_s
    return found


def drain_finding(device: _Device, limit_v: float, item: str) -> _Finding:
    """14.1.4.1 a's finding of `device`: the most |V_DS| beyond its
    tolerance at which it conducts, at its floor or above, either way,
    held to `limit_v`."""
    found = [
        point
        for point in (
            worst(device.forward, device.floor_ua),
            worst(device.reverse, device.floor_ua),
        )
        if point is not None
    ]
    if not found:
        return held(item, None, limit_v)
    return held(item, max(found, key=lambda point: point.beyond_v), limit_v)


def bidirectional_finding(device: _Device, limit_v: float, item: str) -> _Finding:
    """14.1.4.1 e's finding of `device`, an NMOS: of the most |V_DS| beyond
    its tolerance at which it conducts each way, at its floor or above,
    the lesser, held to `limit_v`, so that it is over where it conducts at
    a high V_DS each way; 0 where it conducts one way alone."""
    forward = worst(device.forward, device.floor_ua)
    reverse = worst(device.reverse, device.floor_ua)
    if forward is None or reverse is None:
        return held(item, None, limit_v)
    return held(item, min(forward, reverse, key=lambda p: p.beyond_v), limit_v)


def mosfets(
    dut_devices: Sequence[tuple[str, Sequence[str], circuit_pb2.Device]],
) -> list[tuple[str, str, circuit_pb2.Mosfet]]:
    """The MOSFETs of `dut_devices` (`operating_point.flat_devices`), each
    by its name in the block's flat netlist and as an item names it, "M3",
    "X1:M3" (`items.device`), in their order."""
    return [
        (flat, items.device(instances, placed.name), placed.mosfet)
        for flat, instances, placed in dut_devices
        if placed.WhichOneof("kind") == "mosfet"
    ]


def stated(package: circuit_pb2.Package, top: str) -> frozenset[str]:
    """Each MOSFET that a module of `package` states aging-critical, module
    `top`'s and those of the modules that it places, at every level, where
    each is placed, as an item names it (`items.device`), "M3", "X1:M3": a
    child's statement stays its own, as a child's intents do
    (decisions/schematics.md, "Coupling classifications use the typed
    intents API ..."), and holds wherever it is placed."""
    modules = {module.name: module for module in package.modules}

    def walk(module: circuit_pb2.Module, path: tuple[str, ...]) -> Iterator[str]:
        if module.WhichOneof("body") != "netlist":
            # SPICE text states nothing.
            return
        for device in circuit_intents.aging_critical(module):
            yield items.device(path, device)
        for instance in module.netlist.instances:
            yield from walk(modules[instance.module], (*path, instance.name))

    return frozenset(walk(modules[top], ()))


def _figure(limits: signoff_pb2.HotCarrierFigures, field: str) -> float | str:
    """`field`'s figure of `limits`, or why the source gives none: the
    drain's fraction, or the current per square in nA."""
    figure = getattr(limits, field)
    which = figure.WhichOneof("figure")
    if which == "unchecked":
        return figure.unchecked.reason
    expected = "fraction" if field == FRACTION else "per_square"
    if which != expected:
        raise HotCarriersError(
            f"the PDK's answer gives no {field} figure, nor why (signoff.{HAZARD})"
        )
    if field == FRACTION:
        return float(figure.fraction)
    return quantity.value_in(figure.per_square, "nA")


def device_findings(
    pdk: Pdk,
    limits: signoff_pb2.HotCarrierFigures,
    devices: Sequence[tuple[str, Sequence[str], circuit_pb2.Device]],
    readings: Readings,
    states: Sequence[str],
    aging_critical: Collection[str] = (),
) -> tuple[list[_Device], int]:
    """Each MOSFET of `devices` at its class's least length, with its
    findings against `limits`, from `readings` at the DC states `states`
    and over the activities' periods, in the order of `devices`, those
    that `aging_critical` names, as an item names a device, with b's too;
    and how many are longer."""
    fraction = _figure(limits, FRACTION)
    per_square = _figure(limits, CURRENT)
    found: list[_Device] = []
    longer = 0
    for flat, item, mosfet in mosfets(devices):
        if mosfet.length_nm > least_nm(pdk, mosfet):
            longer += 1
            continue
        device = _Device(
            device=item,
            device_class=mosfet.device_class,
            kind=kind(mosfet),
            length_um=mosfet.length_nm / 1000,
            width_um=squares(mosfet) * mosfet.length_nm / 1000,
        )
        periods = _periods(flat, item, readings, states)
        device.forward.extend(frontier(periods, 1.0))
        device.reverse.extend(frontier(periods, -1.0))
        drain = drain_figure(pdk, mosfet)
        reasons = [
            reason
            for reason in (
                drain.reason if isinstance(drain, pdk_pb2.Unchecked) else None,
                fraction if isinstance(fraction, str) else None,
                per_square if isinstance(per_square, str) else None,
            )
            if reason is not None
        ]
        findings = [(DRAIN, drain_finding)]
        if device.kind == "nmos":
            findings.append((BIDIRECTIONAL, bidirectional_finding))
        if item in aging_critical:
            # b's measure is a's, of the devices that the block states.
            findings.append((AGING_CRITICAL, drain_finding))
        for name, finding in findings:
            named = f"{item}: {name}"
            if reasons:
                getattr(device, _FIELDS[name]).CopyFrom(
                    _Finding(item=named, unchecked="; ".join(reasons))
                )
                continue
            assert isinstance(drain, pdk_pb2.VoltageFigure)
            assert isinstance(fraction, float) and isinstance(per_square, float)
            device.floor_ua = per_square * 1e-3 * squares(mosfet)
            getattr(device, _FIELDS[name]).CopyFrom(
                finding(device, fraction * quantity.value_in(drain.at_most, "V"), named)
            )
        found.append(device)
    return found, longer


def held_by(device: _Device) -> list[_Finding]:
    """The findings of `device` that the figures hold, each both: a's, of
    an NMOS, e's, and, of a stated device, b's."""
    found = [device.drain]
    for name in ("bidirectional", "aging_critical"):
        if device.HasField(name):
            found.append(getattr(device, name))
    return [finding for finding in found if not finding.unchecked]


def measure_target(
    package: circuit_pb2.Package,
    pdk: Pdk,
    filled: check_estimates.Filled[signoff_pb2.Signoff],
    spec: Spec[Any, Any] | None,
    target: str,
    read: Read,
) -> hot_carriers_report_pb2.HotCarriersReport:
    """The report that `target`'s action writes of the circuit `package`,
    whose spec is `spec` (None for a block without one), on `pdk`, whose
    answers, filled from Ledare's estimates, are `filled`: how many MOSFETs
    it has, at every level, and each at its class's least length, at the
    DC states and over the activities' periods that the spec declares,
    which `read` gives at each condition (`conditions_of`); without what
    the target lists, which its test reads. Reported as unchecked: a PDK
    that answers the hazard unchecked, and, of a block with a MOSFET, a
    block without a spec or a spec that declares no DC state and no
    activity. A block without a MOSFET measures nothing. What kept it from
    measuring (a use without a lifetime, or that the electromigration
    check's limits don't cover, which then simulates nothing; a descriptor
    without a class's least length or most V_DS) is the report's
    `error`."""
    report = hot_carriers_report_pb2.HotCarriersReport(cell=package.top, pdk=pdk.name)
    spec_class = type(spec) if spec is not None else None
    pool_measuring.declare(report, spec_class)
    answer = filled.answers.hot_carriers
    report.mosfets = pool_measuring.count(package, (MOSFET,))
    report.unchecked = pool_measuring.unchecked(
        report, spec is not None, pdk.name, answer, target, report.mosfets
    )
    if report.unchecked:
        return report
    limits = answer.limits
    report.source = answer.source
    report.guideline = answer.guideline
    try:
        figures.required(answer, HAZARD, pdk=pdk.name, error=HotCarriersError)
        for field, kept in ((FRACTION, "fraction"), (CURRENT, "na_per_square")):
            figure = _figure(limits, field)
            if isinstance(figure, float):
                setattr(report, kept, figure)
        if not report.mosfets:
            # Nothing at risk, and so nothing to read or simulate, once the
            # answer is one that the check can hold.
            return report
        assert spec is not None and spec_class is not None
        report.states.extend(state.name for state in dc_states(spec_class))
        report.activities.extend(found.name for found in activities(spec_class))
        devices = operating_point.flat_devices(spec.dut)
        named = stated(package, package.top)
        report.aging_critical.extend(
            item for _, item, _ in mosfets(devices) if item in named
        )
        conditions = conditions_of(spec, Tech(pdk), target)
        report.conditions = described(conditions)
        found, report.longer = device_findings(
            pdk, limits, devices, read(spec, conditions), report.states, named
        )
        report.devices.extend(found)
        for fill in filled.of(HAZARD):
            rest = [finding for device in report.devices for finding in held_by(device)]
            words = fill.words(len(rest))
            report.estimated.append(words)
            for finding in rest:
                finding.estimates.append(words.estimate)
    except (*pool_measuring.ERRORS, HotCarriersError) as error:
        # What the block's use, its circuit or the PDK's answer gives the
        # check that it can't take (`pool_measuring.ERRORS`).
        del report.devices[:]
        del report.estimated[:]
        report.error = str(error)
    return report
