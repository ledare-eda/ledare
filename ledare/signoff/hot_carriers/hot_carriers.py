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
action's program contains; the action's program is hot_carriers_report.rs.

The measuring is Rust's, the crate `signoff_hot_carriers`
(hot_carriers.rs; proposals/layout_in_rust.md, step 16f), which reads the
readings' currents and voltages as the other checks of the pool read them,
the channels as channel_readings.py reads them, and the block's devices as
the voltage check's crate walks them, and which this module calls through
the check's extension, `ledare.signoff.hot_carriers._hot_carriers`: each of
its functions here takes and gives what the Python's did, its messages
crossing as their bytes, and raises what the Python raised, of its class and
words; each report the bytes that this module's Python gave.
"""

from __future__ import annotations

from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass

import numpy as np
import numpy.typing as npt

from ledare.circuit import circuit_pb2
from ledare.pdk import check_estimates, pdk_pb2, signoff_pb2
from ledare.pdk.pdk import Pdk
from ledare.signoff import readings as signoff_readings
from ledare.signoff.channel_values import Channels
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Currents
from ledare.signoff.hot_carriers import _hot_carriers, hot_carriers_report_pb2
from ledare.signoff.hot_carriers.channel_readings import ChannelReadings
from ledare.signoff.hot_carriers.channel_readings_pb2 import HotCarriersReadings
from ledare.signoff.readings import Voltages
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.voltages.voltages import dut_of, from_file, head_of, pool_of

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

_Device = hot_carriers_report_pb2.HotCarrierDevice
_Finding = hot_carriers_report_pb2.HotCarrierFinding
_Point = hot_carriers_report_pb2.HotCarrierPoint

# A terminal's current or voltage at each time of a period; at a DC state,
# a series of one time.
Series = npt.NDArray[np.float64]

# A device of the block's flat netlist, by its name there, the instances
# that place it and the device (operating_point.py's `flat_devices`).
_Flat = tuple[str, Sequence[str], circuit_pb2.Device]

# An activity's channels as they cross to the extension: where, its times,
# each MOSFET's current and each one's terminals' voltages, each an array
# that the extension reads of its buffer.
# A series as the extension takes it (`_array`).
_Series = npt.NDArray[np.float64] | np.float64

_ChannelTuple = tuple[
    str,
    str,
    _Series,
    list[tuple[str, _Series]],
    list[tuple[str, list[tuple[str, _Series]]]],
]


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


def _array(series: npt.ArrayLike) -> _Series:
    """An array as the extension reads it of its buffer: of doubles, of its
    own shape, which the extension reads as NumPy did; NumPy's scalar a
    scalar, which NumPy indexes in other words than an array of no
    dimensions."""
    found = np.asarray(series, dtype=np.float64)
    return np.float64(found) if isinstance(series, np.generic) else found


def _values(series: npt.ArrayLike) -> tuple[list[float], list[int]]:
    """An array as the extension takes it, few: its values in C order and
    its shape."""
    found = np.asarray(series, dtype=np.float64)
    return found.ravel().tolist(), list(found.shape)


def squares(mosfet: circuit_pb2.Mosfet) -> float:
    """A MOSFET's channel's squares, its width, every finger's and
    multiple's, over its length."""
    return _hot_carriers.squares(mosfet.SerializeToString())


def kind(mosfet: circuit_pb2.Mosfet) -> str:
    """ "nmos" or "pmos"."""
    return _hot_carriers.kind(mosfet.SerializeToString())


def least_nm(pdk: Pdk, mosfet: circuit_pb2.Mosfet) -> int:
    """The least channel length of `mosfet`'s class and polarity, the
    descriptor's. Raises HotCarriersError where it gives none."""
    return _hot_carriers.least_nm(
        pdk.descriptor.SerializeToString(), mosfet.SerializeToString()
    )


def drain_figure(
    pdk: Pdk, mosfet: circuit_pb2.Mosfet
) -> pdk_pb2.VoltageFigure | pdk_pb2.Unchecked:
    """The most |V_DS| of `mosfet`'s class and polarity, the descriptor's
    voltage figure, or why it gives none."""
    figure, found = _hot_carriers.drain_figure(
        pdk.descriptor.SerializeToString(), mosfet.SerializeToString()
    )
    if figure:
        return pdk_pb2.VoltageFigure.FromString(found)
    return pdk_pb2.Unchecked.FromString(found)


def through(drain: Series, source: Series) -> Series:
    """The current through a channel at a DC state, from the currents into
    its drain and its source, in amperes: the lesser of the two where one
    enters and the other leaves, positive from the drain to the source, and
    0 where both enter or both leave. At a DC state no charge flows, so it
    is the channel's, within the junctions' and the gate's leakage; over a
    period a capacitance's current would count (signoff/channels.py)."""
    values, shape = _hot_carriers.through(_values(drain), _values(source))
    return np.array(values, dtype=np.float64).reshape(shape)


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


def frontier(periods: Sequence[_Period], sign: float) -> list[_Point]:
    """The times at which a device conducts one way, from its drain to its
    source (`sign` 1) or back (-1), in the direction of its V_DS beyond
    its tolerance, each the most |V_DS| beyond its tolerance of all those
    at its current or more: the current falling and the |V_DS| rising from
    one to the next, the earliest where several are as far."""
    return [
        _Point.FromString(found)
        for found in _hot_carriers.frontier(
            [
                (
                    period.at.state,
                    period.at.condition,
                    _values(period.times),
                    _values(period.current),
                    _values(period.drain_v),
                    _values(period.source_v),
                    period.reltol,
                )
                for period in periods
            ],
            sign,
        )
    ]


def worst(way: Sequence[_Point], floor_ua: float) -> _Point | None:
    """Of a way's frontier, the most |V_DS| beyond its tolerance at which
    the device conducts at `floor_ua` or above: the last of its points
    there; None where it doesn't conduct so."""
    k = _hot_carriers.worst([point.SerializeToString() for point in way], floor_ua)
    return None if k is None else way[k]


def held(item: str, point: _Point | None, limit_v: float) -> _Finding:
    """A finding of `item` at `point`, its |V_DS| held to `limit_v`
    (`holding.held`); 0 where there is none."""
    return _Finding.FromString(
        _hot_carriers.held(
            item, None if point is None else point.SerializeToString(), limit_v
        )
    )


def drain_finding(device: _Device, limit_v: float, item: str) -> _Finding:
    """14.1.4.1 a's finding of `device`: the most |V_DS| beyond its
    tolerance at which it conducts, at its floor or above, either way,
    held to `limit_v`."""
    return _Finding.FromString(
        _hot_carriers.drain_finding(device.SerializeToString(), limit_v, item)
    )


def bidirectional_finding(device: _Device, limit_v: float, item: str) -> _Finding:
    """14.1.4.1 e's finding of `device`, an NMOS: of the most |V_DS| beyond
    its tolerance at which it conducts each way, at its floor or above,
    the lesser, held to `limit_v`, so that it is over where it conducts at
    a high V_DS each way; 0 where it conducts one way alone."""
    return _Finding.FromString(
        _hot_carriers.bidirectional_finding(device.SerializeToString(), limit_v, item)
    )


def _crossing(devices: Sequence[_Flat]) -> list[tuple[str, list[str], bytes]]:
    """`devices` as the extension takes them."""
    return [
        (flat, list(instances), device.SerializeToString())
        for flat, instances, device in devices
    ]


def mosfets(
    dut_devices: Sequence[_Flat],
) -> list[tuple[str, str, circuit_pb2.Mosfet]]:
    """The MOSFETs of `dut_devices` (`operating_point.flat_devices`), each
    by its name in the block's flat netlist and as an item names it, "M3",
    "X1:M3" (`items.device`), in their order."""
    return [
        (dut_devices[k][0], item, dut_devices[k][2].mosfet)
        for k, item in _hot_carriers.mosfets(_crossing(dut_devices))
    ]


def stated(package: circuit_pb2.Package, top: str) -> frozenset[str]:
    """Each MOSFET that a module of `package` states aging-critical, module
    `top`'s and those of the modules that it places, at every level, where
    each is placed, as an item names it (`items.device`), "M3", "X1:M3": a
    child's statement stays its own, as a child's intents do
    (decisions/schematics.md, "Coupling classifications use the typed
    intents API ..."), and holds wherever it is placed."""
    return frozenset(_hot_carriers.stated(package.SerializeToString(), top))


def _states(
    values: Mapping[At, Mapping[str, Mapping[str, float]]], which: str
) -> bytes:
    """`values`, of the DC states, as the readings record them in their
    part `which`, "currents" or "voltages"."""
    found = PoolReadings()
    for at, held_values in values.items():
        getattr(found, which).add(
            state=at.state,
            condition=at.condition,
            held=signoff_readings.held(held_values),
        )
    return found.SerializeToString()


def _channel_values(found: Mapping[At, Channels]) -> list[_ChannelTuple]:
    """`found`, the channels, as the extension takes them."""
    return [
        (
            at.state,
            at.condition,
            _array(period.times),
            [(device, _array(values)) for device, values in period.amperes.items()],
            [
                (device, [(t, _array(v)) for t, v in terminals.items()])
                for device, terminals in period.volts.items()
            ],
        )
        for at, period in found.items()
    ]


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
    found, longer = _hot_carriers.device_findings(
        pdk.descriptor.SerializeToString(),
        limits.SerializeToString(),
        _crossing(devices),
        _states(readings.currents, "currents"),
        _states(readings.voltages, "voltages"),
        _channel_values(readings.channels),
        list(states),
        list(aging_critical),
    )
    return [_Device.FromString(device) for device in found], longer


def held_by(device: _Device) -> list[_Finding]:
    """The findings of `device` that the figures hold, each both: a's, of
    an NMOS, e's, and, of a stated device, b's."""
    return [
        getattr(device, name)
        for name in _hot_carriers.held_by(device.SerializeToString())
    ]


def _channels_of(
    readings: ChannelReadings,
) -> tuple[HotCarriersReadings | None, list[_ChannelTuple]]:
    """The channels of `readings` as the extension reads them: of a
    file's, their message, which holds the channels or what reading them
    failed with, which the extension reads a period at a time; of readings
    built in process, the channels, read now, as
    `ChannelReadings.channels` read them."""
    if readings._channels is None:
        return readings.channel_message, []
    return None, _channel_values(dict(readings._channels()))


def measure_target(
    package: circuit_pb2.Package,
    pdk: Pdk,
    filled: check_estimates.Filled[signoff_pb2.Signoff],
    readings: ChannelReadings,
    target: str,
) -> hot_carriers_report_pb2.HotCarriersReport:
    """The report that `target`'s action writes of the circuit `package`,
    whose spec and pools it reads in `readings` (channel_readings.py), on
    `pdk`, whose answers, filled from Ledare's estimates, are `filled`: how
    many MOSFETs it has, at every level, and each at its class's least
    length, at the DC states and over the activities' periods that the
    spec declares, which `readings` give at each condition (`conditions`),
    the DC states' currents and voltages first, then the activities'
    channels; without what
    the target lists, which its test reads. Reported as unchecked: a PDK
    that answers the hazard unchecked, and, of a block with a MOSFET, a
    block without a spec or a spec that declares no DC state and no
    activity. A block without a MOSFET measures nothing. What kept it from
    measuring (a use without a lifetime, or that the electromigration
    check's limits don't cover, which then simulates nothing; a descriptor
    without a class's least length or most V_DS) is the report's
    `error`. The pool's part and the channels are read only where the check
    reads them, and each fill's record where the check puts it in
    words."""
    return hot_carriers_report_pb2.HotCarriersReport.FromString(
        _hot_carriers.measure(
            package.SerializeToString(),
            pdk.descriptor.SerializeToString(),
            filled.answers.SerializeToString(),
            [fill.hazard for fill in filled.fills],
            lambda k: filled.fills[k].record.SerializeToString(),
            head_of(readings),
            lambda: pool_of(readings),
            from_file(readings),
            lambda: _channels_of(readings),
            target,
            None if from_file(readings) else lambda: dut_of(readings),
        )
    )
