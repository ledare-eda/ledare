"""The speed-critical fanout check of a block's circuit: the devices whose
gates each net that the block states speed-critical drives, against a
figure, in the sign-off report's findings (docs/proposals/done/
pdk_rules.md, G12).

GF180MCU's 14.1.4.1 c reads: "In the event of high fanout (>10),
speed-critical circuits should preferably be partitioned so that each
driver has smaller number of fanouts." Which nets are speed-critical is
the block's to say, as only its use knows which edges it needs fast: a
net that the block's module states so (`SpeedCritical` in
ledare/schematic/intents.py), which validation holds to a signal net of
the module (circuit/validate.py). A net's fanout is the devices whose
gates are on it, each once, as a logic gate's input counts once however
many fingers or copies its transistors have: a MOSFET of several fingers,
or a multiplier, is one device. It counts through the hierarchy: a
module that the block places, at every level, whose port is on the net,
adds the devices whose gates are on that port's net within it. A device
whose source or drain alone is on the net, or a resistor or a capacitor,
is no fanout.

It reads the circuit, as the well bias's check does
(signoff/well_bias/well_bias.py): each
module's statements, the block's own and those of the modules that it
places, at every level, each where it is placed, each net's devices
within the module that states it, whatever the module that places it
joins to the net, as a child's intents stay local to it
(decisions/schematics.md, "Coupling classifications use the typed
intents API ..."). A module of SPICE text, whose devices it can't see, is
its error. Its items are the stated nets, as the block lists them: the
block's own by its name, "clk", and a placed block's by the path of its
instances, "X1/clk", as the well bias names a placed block's other nets;
its value the net's fanout, against the figure, which it must not exceed;
its `context` names the devices, "M0, M7, M8 and 2 more". A circuit that
states no net has no finding. The answer says whether it runs: by its
figure (`limits`); one that is unchecked the report lists without a
finding.

The check is the crate `speed_critical_fanout`'s
(speed_critical_fanout.rs), which this module calls through the sign-off
report's extension, `ledare.signoff._report`, the circuit and the answer
crossing as their bytes (proposals/layout_in_rust.md, step 15a)."""

from __future__ import annotations

from dataclasses import dataclass

from ledare.circuit import circuit_pb2
from ledare.pdk import signoff_pb2
from ledare.signoff import _report, report_pb2
from ledare.signoff.messages import serialized

HAZARD = "speed_critical_fanout"


class FanoutError(ValueError):
    """The check can't see a device of the circuit."""


@dataclass(frozen=True)
class Net:
    """A net that a module states speed-critical, as an item names it, and
    the devices whose gates it drives, as an item names a device
    (`items.device`), in their natural order."""

    item: str
    devices: tuple[str, ...]


def findings(
    package: circuit_pb2.Package, hazard: signoff_pb2.SpeedCriticalFanout
) -> list[report_pb2.SignoffFinding]:
    """The speed-critical fanout's findings of the circuit `package`, its
    top module the block's: each stated net's fanout against the figure,
    whether or not it exceeds it; none where the circuit states none, or
    the PDK doesn't answer the hazard by its figure. Raises a FanoutError
    where a module is SPICE text."""
    if hazard.WhichOneof("answer") != "limits":
        return []
    found = _report.fanout_findings(
        serialized(package, circuit_pb2.Package, "modules"),
        serialized(hazard, signoff_pb2.SpeedCriticalFanout, "limits"),
        FanoutError,
    )
    return [report_pb2.SignoffFinding.FromString(f) for f in found]


def held(package: circuit_pb2.Package) -> int:
    """How many nets of the circuit `package` the check holds: each that a
    module states speed-critical, where it is placed (`nets`)."""
    return len(nets(package))


def nets(package: circuit_pb2.Package) -> list[Net]:
    """Each net that a module of the circuit `package` states speed-critical,
    its top module's and those of the modules that it places, at every
    level, where each is placed, with the devices whose gates it drives
    within that module, in the natural order of their items, and the
    devices so, those alike in it ("M1", "M01") by their names. Raises a
    FanoutError on a module of SPICE text."""
    found = _report.fanout_nets(
        serialized(package, circuit_pb2.Package, "modules"), FanoutError
    )
    return [Net(item, tuple(devices)) for item, devices in found]
