"""The high-voltage wells' check (docs/proposals/done/signoff.md,
"Safe operating voltages", on SKY130's high-voltage wells): every well on a
net above a voltage is covered by a marker, as the PDK's answer to the
hazard states the rule (`Signoff.high_voltage_wells`, `HighVoltageWellRule`
in ledare/pdk/signoff.proto), which its sign-off file gives
(`signoff.load`): SKY130's "All nwell connected to voltages greater than
1.8V must be enclosed by hvi". It reads the drawn cell and the
electromigration check's pool:

- the cell's wells (`wells`): the touching shapes of the rule's layer, flat,
  each a well, on the net that its shapes carry, which `Layout.finish`
  gives an n-well, the net of the taps in it (`connectivity.well_nets`),
  as the cell names it (`Nets`), and whether the marker's shapes cover it
  (`covered`);
- each net's voltage at each DC state that the block's spec declares
  (`net_voltages`), and its highest over each activity's period
  (`net_peaks`), at the conditions of the supply that the rule states
  (`HighVoltageWellRule.supply_scale`, `at_scale`), every MOSFET corner
  with every passive corner, from the pool's last stage, which holds each
  device at its terminals' voltages, and its activity benches, which keep
  them over their periods (proposals/done/signoff.md's step 7a), so that the
  check simulates nothing of its own. The rule's supply, as its voltage names a
  supply's domain, which the supplies' tolerance takes above it: SKY130's
  states its nominal supply, where its 1.8 V wells sit at 1.95 V at 1.083
  of their supply.

A net falls short where its highest voltage is above the rule's, beyond
the tolerance of the analysis that gave it (`holding.tolerance`, in
volts), and a well on it isn't covered. A well that no tap ties is an
error, as LVS would find its devices' bodies on no net. The schematic's
voltages, not the layout's, as the voltage check's.

The report (`HighVoltageWellsReport`, high_voltage_wells_report.proto)
says what ran: the rule and its source, the conditions, the DC states and
activities read, how many n-wells the cell has, and every net that a
well is on, by its name in
`known_violations`: the net as the cell names it, "vdd", "X1/mid"; and
what the spec declares and refuses, which the test holds the target's
opt-out to. The test's verdict is high_voltage_wells_reading.py's, a
library apart, which no action's program contains; the action's program is
high_voltage_wells_report.rs, the crate's, which a sweep runs as a process
(high_voltage_wells_program.py); this module calls the crate in process.

The measuring is Rust's, the crate `signoff_high_voltage_wells`
(high_voltage_wells.rs; proposals/layout_in_rust.md, step 16e), which reads
the live cell as plain flat data, its shapes of the layers that the check
reads as `Cell.flat` gives them and its nets as `Nets` keeps them, which
the program reads of the layout action's library instead, the readings'
voltages and the block's devices
as the voltage check's crate reads them, and which this module calls
through the check's extension,
`ledare.signoff.high_voltage_wells._high_voltage_wells`: each of its
functions here takes and gives what the Python's did, its messages and its
cells crossing as their bytes, and raises what the Python raised, of its
class and words; each report the bytes that this module's Python gave.
"""

from __future__ import annotations

from collections.abc import Collection, Iterable, Mapping, Sequence
from dataclasses import dataclass

from ledare.circuit import circuit_pb2
from ledare.layout import connectivity
from ledare.layout.cell import Cell, Nets
from ledare.layout.geometry import Rect
from ledare.pdk import high_voltage_well_rule_pb2, signoff_pb2
from ledare.pdk.pdk import Pdk
from ledare.signoff.electromigration.at import At
from ledare.signoff.high_voltage_wells import (
    _high_voltage_wells,
    high_voltage_wells_report_pb2,
)
from ledare.signoff.readings import Readings, Voltages, VoltageWaveforms, cycled, held
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.voltages.voltages import dut_of, from_file, head_of, pool_of
from ledare.spec.conditions import Condition

# A device of the block's flat netlist, by its name there, the instances
# that place it and the device (operating_point.py's `flat_devices`).
_Flat = tuple[str, Sequence[str], circuit_pb2.Device]

# A rectangle as it crosses to the extension, its edges.
_Edges = tuple[int, int, int, int]


class HighVoltageWellsError(ValueError):
    """A cell or a use that the check can't hold to the rule."""


@dataclass(frozen=True)
class Well:
    """A well: the touching shapes of the rule's layer, flat, where they
    are in the cell, and the net that the taps in it tie it to, which its
    shapes carry, as the cell names it."""

    rects: tuple[Rect, ...]
    net: str


@dataclass(frozen=True)
class Peak:
    """A net's highest voltage over an activity's period, and how far into
    the period it is, in seconds."""

    volts: float
    into_s: float


# A shape of the live cell, flat, as it crosses to the extension: its
# layer, its rectangle's edges, the path of the cell that it is in and its
# net.
_Shape = tuple[str, _Edges, str, str]


def _edges(rect: Rect) -> _Edges:
    return (rect.x0, rect.y0, rect.x1, rect.y1)


def _flat(cell: Cell, layers: Collection[str]) -> tuple[str, list[_Shape]]:
    """`cell`'s name and its shapes, flat, of `layers`, in `Cell.flat`'s
    order, as the extension reads them: every shape walked, as `Cell.flat`
    walks them, so that one placed past 64 bits raises its OverflowError,
    of any layer."""
    return cell.name, [
        (shape.layer, _edges(shape.rect), path, shape.net)
        for path, shape in cell.flat()
        if shape.layer in layers
    ]


def _names(
    cell: Cell, package: circuit_pb2.Package
) -> list[tuple[str, list[tuple[str, str]], str]]:
    """The nets of `cell`, the layout of `package`'s top module, as `Nets`
    keeps them, each placed cell's ports and the prefix of its other nets
    by its path, as the extension reads them."""
    nets = Nets(cell, package)
    return [
        (path, list(outer.items()), prefix)
        for path, (outer, prefix) in nets._names.items()
    ]


def _crossing(devices: Sequence[_Flat]) -> list[tuple[str, list[str], bytes]]:
    """`devices` as the extension takes them."""
    return [
        (flat, list(instances), device.SerializeToString())
        for flat, instances, device in devices
    ]


def wells(cell: Cell, package: circuit_pb2.Package, layer: str) -> list[Well]:
    """The wells of `cell`, the layout of `package`'s top module, on
    `layer`: its touching shapes and its placed cells', flat, each on the
    net that its shapes carry, as the cell names it (`Nets`), which each
    cell's `Layout.finish` gives its n-wells, the net of the taps in them
    (`connectivity.well_nets`), in the order of their first shape in
    `Cell.flat`. Raises HighVoltageWellsError for a well that no tap ties,
    whose shapes carry no net, or that taps tie to two nets."""
    names = _names(cell, package)
    name, shapes = _flat(cell, (layer,))
    return [
        Well(tuple(Rect(*edges) for edges in rects), net)
        for rects, net in _high_voltage_wells.wells(name, shapes, names, layer)
    ]


def covered(well: Well, markers: Iterable[Rect]) -> bool:
    """Whether `markers`, the marker's shapes, cover every shape of
    `well`, each pulled of `markers` where it is subtracted, none once the
    well is covered."""
    return _high_voltage_wells.covered([_edges(r) for r in well.rects], markers)


def net_voltages(
    package: circuit_pb2.Package,
    devices_of: Sequence[_Flat],
    cell: Cell,
    volts: Voltages,
) -> dict[str, float]:
    """Each net's voltage, as `cell`, the layout of `package`'s top module,
    names it (`Nets`), from `volts`, its devices' terminals' voltages at a
    DC state and condition, by the device's name in the block's flat
    netlist (`operating_point.flat_devices`, `devices_of`) and terminal: a
    net is any terminal's that is on it, as every terminal on a net of the
    held devices is at its voltage."""
    names = _names(cell, package)
    state = PoolReadings()
    state.voltages.add(held=held(volts))
    return dict(
        _high_voltage_wells.net_voltages(
            names, _crossing(devices_of), state.SerializeToString()
        )
    )


def net_peaks(
    package: circuit_pb2.Package,
    devices_of: Sequence[_Flat],
    cell: Cell,
    period: VoltageWaveforms,
) -> dict[str, Peak]:
    """Each net's highest voltage over `period`, its devices' terminals'
    voltages over an activity's period at a condition, as `net_voltages`
    names and reads a net, at the earliest time where it is highest."""
    names = _names(cell, package)
    found = PoolReadings()
    found.voltages.add(cycled=cycled(period.times, period.volts))
    return {
        net: Peak(volts, into_s)
        for net, volts, into_s in _high_voltage_wells.net_peaks(
            names, _crossing(devices_of), found.SerializeToString()
        )
    }


def findings(
    rule: high_voltage_well_rule_pb2.HighVoltageWellRule,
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
    than its tolerance, a node's in the analysis that gave it
    (`holding.tolerance`), and whether `markers`, the marker's
    shapes, cover its wells. Raises HighVoltageWellsError for a net that a
    state or a period doesn't give."""
    return [
        high_voltage_wells_report_pb2.WellFinding.FromString(found)
        for found in _high_voltage_wells.findings(
            rule.SerializeToString(),
            [([_edges(r) for r in w.rects], w.net) for w in found_wells],
            [_edges(r) for r in markers],
            [
                (at.state, at.condition, list(volts.items()))
                for at, volts in states.items()
            ],
            [
                (
                    at.state,
                    at.condition,
                    [(net, peak.volts, peak.into_s) for net, peak in peaks.items()],
                )
                for at, peaks in periods.items()
            ],
        )
    ]


def at_scale(conditions: Sequence[Condition], scale: float) -> list[Condition]:
    """Those of `conditions` at `scale` of the use's nominal supplies."""
    if not conditions:
        # No scale read, as Python's comprehension of none read none.
        return []
    return [
        conditions[k]
        for k in _high_voltage_wells.at_scale(
            [condition.supply_scale for condition in conditions], scale
        )
    ]


def well_count(cell: Cell) -> int:
    """How many n-wells `cell` has, flat: the touching shapes of Ledare's
    n-well, the same on every PDK, whatever the PDK answers, which
    `Layout.finish` gives the net of its taps (`connectivity.NWELL`), tied
    by a tap or not, so that a well that no tap ties is the check's to find
    (`wells`), not a cell without a well, which has nothing at risk."""
    return _high_voltage_wells.well_count(*_flat(cell, (connectivity.NWELL,)))


def measure_target(
    cell: Cell,
    package: circuit_pb2.Package,
    pdk: Pdk,
    answer: signoff_pb2.HighVoltageWells,
    readings: Readings,
    target: str,
) -> high_voltage_wells_report_pb2.HighVoltageWellsReport:
    """The report that `target`'s action writes of `cell`, the layout of
    `package`'s top module, whose spec and pool it reads in `readings`
    (signoff/readings.py), on `pdk`, which answers the hazard by `answer`
    (`signoff.load`):
    how many n-wells the cell has (`well_count`), and each net
    that a well is on, its highest voltage at the DC states and over the
    activities' periods that the spec declares, which `readings` give at
    each condition of the pool (`conditions`), at those of the supply that
    the rule states, against the rule, and whether the marker covers its
    wells;
    without what the target lists, which its test reads. Reported as
    unchecked: a PDK that answers the hazard unchecked, and, of a cell with
    an n-well, a block without a spec or a spec that declares no DC state
    and no activity. A cell without one measures nothing. What kept
    it from measuring (a use without a lifetime or the rule's supply, or
    that the electromigration check's limits don't cover, which then
    simulates nothing; a rule without a supply; a well that no tap ties)
    is the report's `error`. The pool's part of `readings` is read only
    where the check reads it, and each device's voltages of it where the
    check reads that device's (voltages.py's `pool_of`)."""
    rule = answer.limits
    name, shapes = _flat(cell, {connectivity.NWELL, rule.well, rule.marker})
    return high_voltage_wells_report_pb2.HighVoltageWellsReport.FromString(
        _high_voltage_wells.measure(
            name,
            shapes,
            lambda: _names(cell, package),
            package.SerializeToString(),
            pdk.descriptor.SerializeToString(),
            answer.SerializeToString(),
            head_of(readings),
            lambda: pool_of(readings),
            from_file(readings),
            target,
            None if from_file(readings) else lambda: dut_of(readings),
        )
    )
