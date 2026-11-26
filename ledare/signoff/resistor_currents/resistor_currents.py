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
resistor_currents_report.rs, the crate's, built of each hazard, which a
sweep runs as a process (resistor_currents_program.py); this module calls
the crate in process.

The measuring is Rust's, the crate `signoff_resistor_currents`
(resistor_currents.rs; proposals/layout_in_rust.md, step 16e), which reads
the readings' currents and the block's devices as the voltage check's
crate reads their voltages, and which this module calls through the
check's extension, `ledare.signoff.resistor_currents._resistor_currents`:
each of its functions here takes and gives what the Python's did, its
messages crossing as their bytes, and raises what the Python raised, of
its class and words; each report the bytes that this module's Python gave.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence

from ledare.circuit import circuit_pb2
from ledare.pdk import signoff_pb2
from ledare.pdk.pdk import Pdk
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Measured, Waveforms
from ledare.signoff.readings import Readings, currents_part
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.resistor_currents import (
    _resistor_currents,
    resistor_currents_report_pb2,
)
from ledare.signoff.voltages.voltages import dut_of, from_file, head_of, pool_of

# Why no figure holds the activities' currents, which the report gives
# unchecked.
TRANSIENTS_UNCHECKED: str = _resistor_currents.TRANSIENTS_UNCHECKED

# What the check holds, its field of `Device.kind`: a block without one has
# nothing at risk.
RESISTOR = "pdk_resistor"

# A resistor's two ends, as its device names them (`PdkResistor`).
_ENDS = ("a", "b")

# A device of the block's flat netlist, by its name there, the instances
# that place it and the device (operating_point.py's `flat_devices`).
_Flat = tuple[str, Sequence[str], circuit_pb2.Device]


class ResistorCurrentsError(ValueError):
    """A descriptor that the check can't hold a resistor to."""


def width_um(resistor: circuit_pb2.PdkResistor) -> float:
    """A resistor's width, in um: each strip's times their number, its
    `multiplier`, as they carry its current side by side."""
    return _resistor_currents.width_um(resistor.SerializeToString())


def current_a(terminals: Mapping[str, float]) -> float:
    """A resistor's current, in amperes, from the current into each of its
    terminals: the larger magnitude of its two ends', which differ by what
    leaves through its body."""
    return _resistor_currents.current_a(terminals[_ENDS[0]], terminals[_ENDS[1]])


def figure(
    limits: signoff_pb2.ResistorCurrentFigures, device_class: str, hazard: str
) -> signoff_pb2.ResistorCurrentFigure:
    """The figure of resistor class `device_class` in `limits`, the PDK's
    answer to `hazard`, the field of `Signoff` that the check holds. Raises
    ResistorCurrentsError where the answer gives none, nor why, naming the
    hazard."""
    k, words = _resistor_currents.figure(
        limits.SerializeToString(), device_class, hazard
    )
    if k is None:
        raise ResistorCurrentsError(words)
    return limits.resistors[k]


def held(
    found: resistor_currents_report_pb2.ResistorCurrentFinding,
    class_figure: signoff_pb2.ResistorCurrentFigure,
) -> None:
    """Holds `found`'s worst current per um to `class_figure`, its class's
    figure: its limit, their ratio and whether it is over it by more than
    its tolerance, the operating point's reltol of itself (tolerances.py's
    `STATIC_RELTOL`), as the held devices' `Op` converges each current to it
    (`holding.held`), or why the source gives none."""
    held_found = _resistor_currents.held(
        found.SerializeToString(), class_figure.SerializeToString()
    )
    found.CopyFrom(
        resistor_currents_report_pb2.ResistorCurrentFinding.FromString(held_found)
    )


def _crossing(devices: Sequence[_Flat]) -> list[tuple[str, list[str], bytes]]:
    """`devices` as the extension takes them."""
    return [
        (flat, list(instances), device.SerializeToString())
        for flat, instances, device in devices
    ]


def resistors(
    dut_devices: Sequence[_Flat],
) -> list[tuple[str, str, circuit_pb2.Device]]:
    """The PDK resistors of `dut_devices` (`operating_point.flat_devices`),
    each by its name in the block's flat netlist and as an item names it,
    "R1", "X1:R1" (`items.device`), in their order."""
    return [
        (dut_devices[k][0], item, dut_devices[k][2])
        for k, item in _resistor_currents.resistors(_crossing(dut_devices))
    ]


def _findings(
    found: Sequence[bytes],
) -> list[resistor_currents_report_pb2.ResistorCurrentFinding]:
    return [
        resistor_currents_report_pb2.ResistorCurrentFinding.FromString(f) for f in found
    ]


def _part(measured: Mapping[At, Measured]) -> bytes:
    """`measured`, currents, as the readings record them, which the
    extension reads."""
    return PoolReadings(currents=currents_part(measured)).SerializeToString()


def state_findings(
    limits: signoff_pb2.ResistorCurrentFigures,
    devices: Sequence[_Flat],
    states: Mapping[At, Mapping[str, Mapping[str, float]]],
    hazard: str,
) -> list[resistor_currents_report_pb2.ResistorCurrentFinding]:
    """Each resistor of `devices` (`operating_point.flat_devices`), its worst
    current per um at `states`, the current into each terminal of each
    device at each DC state and condition, by the device's name in the
    block's flat netlist, in their order, the earliest where several are as
    bad, against its class's figure in `limits`, the PDK's answer to
    `hazard`; in the order of `devices`."""
    return _findings(
        _resistor_currents.state_findings(
            limits.SerializeToString(), _crossing(devices), _part(states), hazard
        )
    )


def transient_findings(
    devices: Sequence[_Flat],
    periods: Mapping[At, Waveforms],
) -> list[resistor_currents_report_pb2.ResistorCurrentFinding]:
    """Each resistor of `devices`, its peak current per um over `periods`,
    the activities' at each condition, unchecked, as no figure holds it
    (`TRANSIENTS_UNCHECKED`); in the order of `devices`."""
    return _findings(
        _resistor_currents.transient_findings(_crossing(devices), _part(dict(periods)))
    )


def measure_target(
    package: circuit_pb2.Package,
    pdk: Pdk,
    hazard: str,
    answer: signoff_pb2.ResistorCurrents,
    readings: Readings,
    target: str,
) -> resistor_currents_report_pb2.ResistorCurrentsReport:
    """The report that `target`'s action writes of the circuit `package`,
    whose spec and pool it reads in `readings` (signoff/readings.py), on
    `pdk`, which
    answers `hazard`, the field of `Signoff` that the action holds,
    `resistor_currents` or `preferred_resistor_currents`, by `answer`
    (`signoff.load`), and whether it is a guideline: how many resistors it
    has, at every level, and each one's worst current per um at the DC
    states that the spec declares, and its peak over the activities'
    periods, which `readings` give at each condition (`conditions`);
    without what the target lists, which its test reads. Reported as
    unchecked: a PDK that answers the hazard unchecked, and, of a block
    with a resistor, a block without a spec or a spec that declares no DC
    state and no activity. A block without a resistor measures nothing.
    What kept it from measuring (a use without a lifetime, or that the
    electromigration check's limits don't cover, which then simulates
    nothing; a descriptor without a class's figure) is the report's
    `error`. The pool's part of `readings` is read only where the check
    reads it, and each device's currents of it where the check reads that
    device's (voltages.py's `pool_of`)."""
    return resistor_currents_report_pb2.ResistorCurrentsReport.FromString(
        _resistor_currents.measure(
            package.SerializeToString(),
            pdk.descriptor.SerializeToString(),
            hazard,
            answer.SerializeToString(),
            head_of(readings),
            lambda: pool_of(readings),
            from_file(readings),
            target,
            None if from_file(readings) else lambda: dut_of(readings),
        )
    )
