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
voltages_report.rs, the crate's, which a sweep runs as a process
(voltages_program.py); this module calls the crate in process.

The measuring is Rust's, the crate `signoff_voltages`
(voltages.rs, series.rs; proposals/layout_in_rust.md, step 16d), which
this module calls through the check's extension,
`ledare.signoff.voltages._voltages`, and which gives each report the bytes
that this module's Python gave: each of its functions here takes and gives
what the Python's did, its messages crossing as their bytes, its arrays
as lists, and raises what the Python raised, of its class and words,
under NumPy's default error policy, which warned of an invalid operation
and went on: the crate neither warns nor raises where a caller's policy
would have made one raise (`np.errstate`, or warnings as errors), as no
test sets one around the checks.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from typing import NamedTuple

import numpy as np
import numpy.typing as npt

from ledare.circuit import circuit_pb2
from ledare.circuit import devices as circuit_devices
from ledare.pdk import (
    check_estimates,
    descriptor_answers_pb2,
    estimated_figure_pb2,
    pdk_pb2,
)
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block
from ledare.signoff.electromigration.at import At
from ledare.signoff.readings import (
    Readings,
    VoltageReadings,
    Voltages,
    VoltageWaveforms,
    voltages_part,
)
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.voltages import _voltages, voltages_report_pb2

# A MOSFET's quantities, in the order that the report lists them, each with
# the figure of its class's polarity (`TerminalVoltages`) that holds it: the
# gate to each other terminal, the drain to the source, and each body
# junction's forward and reverse bias, at the source and at the drain.
MOSFET: dict[str, str] = dict(_voltages.MOSFET)

# The hazard, its field of `Signoff`.
HAZARD: str = _voltages.HAZARD

# A resistor's or a capacitor's, across its terminals a and b, and the
# figure of its class (`PassiveVoltages`).
PASSIVE: dict[str, str] = dict(_voltages.PASSIVE)

# A diode's, across its anode a and its cathode c, either way, and the
# figure of its class (`PassiveVoltages`).
DIODE: dict[str, str] = dict(_voltages.DIODE)

# A class's item of part 1: its figures against the use's highest supply.
SUPPLY: str = _voltages.SUPPLY

QUANTITIES = (*MOSFET, *PASSIVE, *DIODE, SUPPLY)

# What the check holds, the PDK's devices, by their fields of `Device.kind`:
# a block without one has nothing at risk.
DEVICES = tuple(k for k, facts in circuit_devices.KINDS.items() if not facts.ideal)

# The field of a MOSFET's figures that holds a body junction's forward bias.
FORWARD_BIAS: str = _voltages.FORWARD_BIAS

# A terminal's voltage at each time of a period, in volts; at a DC state, a
# series of one time.
Series = npt.NDArray[np.float64]


class VoltagesError(ValueError):
    """A descriptor or a circuit that the check can't hold to its figures."""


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


def _crossing(
    devices: Sequence[Placed],
) -> list[tuple[str, list[str], bytes, list[tuple[str, str]]]]:
    """`devices` as the extension takes them."""
    return [
        (d.flat, list(d.instances), d.device.SerializeToString(), list(d.nets.items()))
        for d in devices
    ]


def _series(values: Mapping[str, npt.ArrayLike]) -> list[tuple[str, list[float]]]:
    """Each terminal's series, as the extension takes them."""
    return [
        (terminal, np.asarray(series, dtype=np.float64).tolist())
        for terminal, series in values.items()
    ]


def _findings(found: Sequence[bytes]) -> list[voltages_report_pb2.VoltageFinding]:
    return [voltages_report_pb2.VoltageFinding.FromString(f) for f in found]


def _part(readings: VoltageReadings) -> bytes:
    """`readings` as the readings record them, which the extension reads."""
    return PoolReadings(voltages=voltages_part(readings)).SerializeToString()


def placed(dut: Block) -> list[Placed]:
    """Each device of `dut`, at every level of its hierarchy, in the order
    of operating_point.py's `flat_devices`, with each of its terminals'
    nets named as an item names a device (`items.device`), by the outermost
    module that has it: a net of `dut`'s own module, a port's among them,
    by its name, "fn"; a net inside a placed block that no port of it
    carries out, by the path of its instances, "X1:mid", "X1/X3:mid"; and a
    net that a port carries out, by the name that the module that places
    the block gives it, so that a node has one name whichever devices it
    joins."""
    return [
        Placed(
            flat, tuple(instances), circuit_pb2.Device.FromString(device), dict(nets)
        )
        for flat, instances, device, nets in _voltages.placed(
            dut.package.SerializeToString()
        )
    ]


def forward_biased(dut: Block) -> dict[str, str]:
    """The junctions that `dut`'s modules state their circuits may
    forward-bias (`ForwardBiased`), at every level of its hierarchy, each by
    its item, "M3: forward V_DB", "X1:M3: forward V_SB", with why: a placed
    block's statement is its own, about its own devices, wherever it is
    placed."""
    return dict(_voltages.forward_biased(dut.package.SerializeToString()))


def quantities(
    device: circuit_pb2.Device, volts: Mapping[str, float]
) -> dict[str, float]:
    """`device`'s quantities at its terminals' voltages, `volts`, by
    terminal: each a magnitude, in volts, a junction's bias 0 where it is
    biased the other way; in `QUANTITIES`' order."""
    return dict(_voltages.quantities(device.SerializeToString(), list(volts.items())))


def tolerances(
    device: circuit_pb2.Device, volts: Mapping[str, Series], reltol: float
) -> dict[str, Series]:
    """How far beyond its figure each of `device`'s quantities may be at
    each time and still meet it, given its terminals' voltages there,
    `volts`, converged to `reltol`, by quantity: each the difference of two
    nodes' voltages, within both's tolerances (`holding.tolerance`)."""
    return {
        quantity: np.array(within, dtype=np.float64)
        for quantity, within in _voltages.tolerances(
            device.SerializeToString(), _series(volts), reltol
        )
    }


def causing_terminals(
    quantity: str, volts: Mapping[str, Series], supply_v: float, reltol: float
) -> tuple[npt.NDArray[np.bool_], npt.NDArray[np.bool_]]:
    """At each time, whether each of the two terminals whose difference
    `quantity` is (the first's mask, then the second's) puts it where it
    is, given their voltages there, `volts`, by terminal, converged to
    `reltol`, at a condition whose supply is `supply_v`: a terminal does
    where it stands beyond the supplies, above `supply_v` or below 0 V, by
    more than its tolerance, and, where the other does too, is as far
    beyond as the other, within both's tolerances."""
    first, second = _voltages.causing_terminals(
        quantity, _series(volts), supply_v, reltol
    )
    return np.array(first, dtype=np.bool_), np.array(second, dtype=np.bool_)


def time_past(times: Series, excess: Series) -> float:
    """The time, in seconds, at which `excess`, a quantity less its tolerance
    and its figure at each of `times`, is above 0: linear between the
    times, as a waveform is between a transient's times
    (signoff/electromigration/entering.py's `period`), each excursion
    summed, in NumPy's order of its sum (the crate `signoff_numpy`)."""
    return _voltages.time_past(
        np.asarray(times, dtype=np.float64).tolist(),
        np.asarray(excess, dtype=np.float64).tolist(),
    )


def figures(
    limits: pdk_pb2.VoltageFigures, device: circuit_pb2.Device
) -> dict[str, pdk_pb2.VoltageFigure]:
    """The figure that holds each of `device`'s quantities, by quantity."""
    return {
        quantity: pdk_pb2.VoltageFigure.FromString(figure)
        for quantity, figure in _voltages.figures(
            limits.SerializeToString(), device.SerializeToString()
        )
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
    tolerance at any time, is beyond the limit (`holding.held`), or why the
    source gives none. `what` names the figure in an error. A published
    figure records its own source or the default `source`; unchecked
    figures record no source."""
    held_found, error = _voltages.held(
        found.SerializeToString(), figure.SerializeToString(), what, beyond_v, source
    )
    # What it recorded before it raised, as the Python's recorded it.
    found.CopyFrom(voltages_report_pb2.VoltageFinding.FromString(held_found))
    if error is not None:
        raise error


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
    return _findings(
        _voltages.supply_findings(
            limits.SerializeToString(),
            [d.SerializeToString() for d in devices],
            supply_v,
            source,
        )
    )


def terminal_findings(
    limits: pdk_pb2.VoltageFigures,
    devices: Sequence[Placed],
    states: Mapping[At, Voltages],
    supplies: Mapping[str, float],
    source: str = "",
) -> list[voltages_report_pb2.VoltageFinding]:
    """Part 2: each of `devices`, each of its quantities' worst at `states`,
    its terminals' voltages at each DC state and condition, each a series of
    one time, within the held devices' `Op`'s tolerance, with the nodes that
    may put it there, at the supply of each condition, `supplies`."""
    return _findings(
        _voltages.terminal_findings(
            limits.SerializeToString(),
            _crossing(devices),
            _part(VoltageReadings(states, {})),
            list(supplies.items()),
            source,
        )
    )


def transient_findings(
    limits: pdk_pb2.VoltageFigures,
    devices: Sequence[Placed],
    periods: Mapping[At, VoltageWaveforms],
    supplies: Mapping[str, float],
    source: str = "",
) -> list[voltages_report_pb2.VoltageFinding]:
    """Part 3: each of `devices`, each of its quantities' worst over every
    time of `periods`, its terminals' voltages over the period of each
    activity at each condition, against the figure that holds it at DC,
    within the transient's tolerance at each time, with how far into the
    period it is worst, the nodes that may put it there, at the supply of
    each condition, `supplies`, and, of one over its figure, how long it
    stays past it (`time_past`)."""
    return _findings(
        _voltages.transient_findings(
            limits.SerializeToString(),
            _crossing(devices),
            _part(VoltageReadings({}, periods)),
            list(supplies.items()),
            source,
        )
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
    found, terminals, transients = _voltages.measure_devices(
        own.SerializeToString(),
        limits.SerializeToString(),
        _crossing(devices),
        lambda: _part(read()),
        supply_v,
        list(supplies.items()),
        source,
    )
    return Measured(_findings(found), _findings(terminals), _findings(transients))


def junction(pdk: Pdk, diode_class: str) -> tuple[str, str]:
    """The class and polarity of the MOSFET whose junction with its body is
    `diode_class`'s own (`DiodeClass.junction_class` and `junction`), as
    the check's figures are keyed: ("core", "nmos"). Raises VoltagesError
    for a class that `pdk`'s descriptor doesn't have, or whose junction it
    doesn't say."""
    return _voltages.junction(pdk.descriptor.SerializeToString(), diode_class)


def junction_key(found: tuple[str, str]) -> str:
    """A junction as a figure of the check is keyed, and an override names
    it: "core: nmos"."""
    return ": ".join(found)


def head_of(readings: Readings) -> bytes:
    """`readings` without their pool's part: what the spec declares, its
    use and, of a file's, its block under test, which the check reads
    first, as the voltage check's and the diode bias's extensions take
    them. Of readings built in process, the extensions read the block under
    test where the checks read it (`dut_of`)."""
    message = readings.message
    found = PoolReadings(spec=message.spec)
    names = ("declared", "use", "dut") if from_file(readings) else ("declared", "use")
    for name in names:
        if message.HasField(name):
            getattr(found, name).CopyFrom(getattr(message, name))
    found.children.update(message.children)
    return found.SerializeToString()


def dut_of(readings: Readings) -> bytes | None:
    """The block under test of `readings`, as its bytes, where the check
    reads it (`Readings.dut`); None where they have none."""
    message = readings.message
    return message.dut.SerializeToString() if message.HasField("dut") else None


def fills_of(
    filled: check_estimates.Filled[pdk_pb2.DescriptorSignoff] | None, hazard: str
) -> tuple[bytes | None, Callable[[int], bytes]]:
    """`filled`'s answers, where given, as the voltage check's and the diode
    bias's extensions take them, each fill of `hazard` by its hazard,
    figure and field; and what gives the `k`th fill's whole record, as its
    bytes, where the check puts it in words, as check_estimates.py's
    `Fill.record` reads its estimate's words only there."""
    fills = [] if filled is None else filled.of(hazard)
    answers = (
        None
        if filled is None
        else descriptor_answers_pb2.DescriptorAnswers(
            answers=filled.answers,
            fills=[
                estimated_figure_pb2.EstimatedFigure(
                    hazard=fill.hazard, figure=fill.figure, field=fill.field
                )
                for fill in fills
            ],
        ).SerializeToString()
    )
    return answers, lambda k: fills[k].record.SerializeToString()


def pool_of(readings: Readings) -> PoolReadings:
    """The pool's part of `readings`, uncopied, as the check reads it: of a
    file's, the readings' message, which holds it; of readings built in
    process with the pool to read, the part, read once and kept, as
    readings.py's `_pool_part` reads and keeps it (`_pool`, `_read`), whose
    refusals the crate makes. readings.py, which the electromigration
    check's planning carries, says no more of which they are, nor gives
    the part uncopied (`Readings.complete` merges it into a copy)."""
    if readings._pool is None:
        return readings.message
    if readings._read is None:
        readings._read = readings._pool()
    return readings._read


def from_file(readings: Readings) -> bool:
    """Whether `readings` are a file's, which the readings action wrote,
    not built in process with the pool to read (readings.py's `_pool`)."""
    return readings._pool is None


def measure_target(
    package: circuit_pb2.Package,
    pdk: Pdk,
    readings: Readings,
    target: str,
    filled: check_estimates.Filled[pdk_pb2.DescriptorSignoff] | None = None,
) -> voltages_report_pb2.VoltagesReport:
    """The report that `target`'s action writes of the circuit `package`,
    whose spec and pool it reads in `readings` (signoff/readings.py), on
    `pdk`: how many of the PDK's devices it has, at every level, the use's
    highest supply against each class of them, and each device's terminals
    at each DC state and over each activity's period that the spec
    declares, which `readings` give at each condition (`conditions`);
    without what the target lists, which its test reads. Reported as
    unchecked: a PDK that answers the hazard unchecked, and, of a block
    with a device, a block without a spec or a spec that declares no DC
    state and no activity. A block without a device measures nothing. What
    kept it from measuring (a use without a lifetime, or that the
    electromigration check's limits don't cover, which then simulates
    nothing; a descriptor whose answer gives no figures, or none of a
    class) is the report's `error`. The figures are the PDK's descriptor's,
    with what it leaves out filled from Ledare's estimates where `filled`
    gives them (check_estimates.py), which hold each device; the use's
    highest supply is held to the PDK's alone, as the cap of a test's
    supplies is, and the report names each estimate that held a device
    (`estimated`). The pool's part of `readings` is read only where the
    check reads it (`pool_of`), and each device's waveforms of it where the
    check reads that device's, so that it holds no copy of them whole."""
    answers, record = fills_of(filled, HAZARD)
    return voltages_report_pb2.VoltagesReport.FromString(
        _voltages.measure(
            package.SerializeToString(),
            pdk.descriptor.SerializeToString(),
            head_of(readings),
            lambda: pool_of(readings),
            # Whether the readings are a file's, whose part alone a check
            # refuses where the action read no pool, as readings.py's
            # `_pool_part` does.
            from_file(readings),
            target,
            answers,
            None if from_file(readings) else lambda: dut_of(readings),
            record,
        )
    )
