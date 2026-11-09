"""The speed-critical fanout check of a block's circuit: the devices whose
gates each net that the block states speed-critical drives, against a
figure, in the sign-off report's findings (ic/ledare/docs/proposals/done/
pdk_rules.md, G12).

GF180MCU's 14.1.4.1 c reads: "In the event of high fanout (>10),
speed-critical circuits should preferably be partitioned so that each
driver has smaller number of fanouts." Which nets are speed-critical is
the block's to say, as only its use knows which edges it needs fast: a
net that the block's module states so (`SpeedCritical` in
ic/ledare/schematic/intents.py), which validation holds to a signal net of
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
finding."""

from __future__ import annotations

import re
from collections.abc import Iterator, Mapping
from dataclasses import dataclass

from ic.ledare.circuit import circuit_pb2
from ic.ledare.circuit import intents as circuit_intents
from ic.ledare.pdk import signoff_pb2
from ic.ledare.signoff import items, report_pb2

HAZARD = "speed_critical_fanout"

# How many of a net's devices its finding names before it counts the rest.
_NAMED = 3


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
    figure = hazard.limits.at_most
    return [
        report_pb2.SignoffFinding(
            hazard=HAZARD,
            item=net.item,
            value=len(net.devices),
            limit=figure,
            ratio=len(net.devices) / figure,
            unit="devices",
            source=hazard.source,
            guideline=hazard.guideline,
            context=_named(net.devices),
        )
        for net in nets(package)
    ]


def _named(devices: tuple[str, ...]) -> str:
    """The devices that a net drives, as a finding's context names them:
    each where they are four at most, else the first three and how many
    more, as the sign-off table names a line's items."""
    if not devices:
        return "No device's gate"
    if len(devices) <= _NAMED + 1:
        shown, more = list(devices), []
    else:
        shown, more = list(devices[:_NAMED]), [f"{len(devices) - _NAMED} more"]
    named = [*shown, *more]
    if len(named) == 1:
        return named[0]
    return f"{', '.join(named[:-1])} and {named[-1]}"


def held(package: circuit_pb2.Package) -> int:
    """How many nets of the circuit `package` the check holds: each that a
    module states speed-critical, where it is placed (`nets`)."""
    return len(nets(package))


def nets(package: circuit_pb2.Package) -> list[Net]:
    """Each net that a module of the circuit `package` states speed-critical,
    its top module's and those of the modules that it places, at every
    level, where each is placed, with the devices whose gates it drives
    within that module. Raises a FanoutError on a module of SPICE text."""
    modules = {m.name: m for m in package.modules}
    found = list(_stated(modules, modules[package.top], ()))
    return sorted(found, key=lambda net: _natural(net.item))


def _stated(
    modules: Mapping[str, circuit_pb2.Module],
    module: circuit_pb2.Module,
    path: tuple[str, ...],
) -> Iterator[Net]:
    """The nets that `module`, placed by the instances `path`, and the
    modules that it places state speed-critical."""
    _see(module, path)
    for net in sorted(circuit_intents.speed_critical(module)):
        driven = sorted(set(_gates(modules, module, net, path)), key=_natural)
        item = "/".join((*path, net))
        yield Net(item, tuple(driven))
    for instance in module.netlist.instances:
        yield from _stated(modules, modules[instance.module], (*path, instance.name))


def _gates(
    modules: Mapping[str, circuit_pb2.Module],
    module: circuit_pb2.Module,
    net: str,
    path: tuple[str, ...],
) -> Iterator[str]:
    """The devices whose gates `net` of `module`, placed by `path`, drives:
    its own, and, through each port of a module that it places on `net`,
    that module's on the port's net."""
    _see(module, path)
    for device in module.netlist.devices:
        if device.WhichOneof("kind") == "mosfet" and device.mosfet.g == net:
            yield items.device(path, device.name)
    for instance in module.netlist.instances:
        for connection in instance.connections:
            if connection.net == net:
                yield from _gates(
                    modules,
                    modules[instance.module],
                    connection.port,
                    (*path, instance.name),
                )


def _see(module: circuit_pb2.Module, path: tuple[str, ...]) -> None:
    """Raises a FanoutError where `module`, placed by `path`, is SPICE text,
    whose devices the check can't see."""
    if module.WhichOneof("body") != "netlist":
        what = f"{'/'.join(path)}, a module of" if path else "the block is"
        raise FanoutError(
            f"{what} SPICE text ({module.name}), whose devices the check can't see"
        )


def _natural(item: str) -> list[tuple[int, str]]:
    """An item's order among items: its numbers by value, so that M9 comes
    before M10."""
    return [
        (int(part), "") if part.isdigit() else (-1, part)
        for part in re.split(r"(\d+)", item)
        if part
    ]
