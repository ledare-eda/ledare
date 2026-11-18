"""The MOS capacitors' check of a block's circuit: the gate area of its
MOSFETs wired as capacitors, together, against a figure, in the sign-off
report's findings (docs/proposals/done/pdk_rules.md, G19).

GF180MCU's 5.3 item 5 reads: "Since thin-gate-oxide integrity is driven by
random process defects, avoid using large gate oxide areas as decoupling
capacitors." A random defect fails the oxide wherever it lands, so the
yield that the capacitors cost grows with their area together, and the
check holds the total: devices in parallel, fingers or a multiplier add up,
as one large device's area would. A MOSFET is wired as a capacitor where its
drain and source are on one net and its gate on another, whatever its
body's net: under the well bias's rules a body is on a rail, so a
capacitor between two other nets leaves its body there, and its oxide costs
the same. A device whose gate is on its drain and source's net too holds
no voltage across its oxide, and is no capacitor. Every device class
counts, thick oxide too: the guideline names thin gate oxide, but no
source read gives a thick gate a lower defect density, so the check
holds both alike.

It reads the circuit, flat, as the well bias's check does
(signoff/well_bias/well_bias.py):
the block's own module and the modules that it places, at every level,
each net as the block's module connects it; and, where it is given them,
the dummies that each module's cell draws and its netlist doesn't have
(`Geometry.dummies` in ledare/layout/cell.proto), each on its module's
nets, its source and drain on one and its gate on its bulk, so a dummy on
a net other than its bulk is a capacitor in the silicon. A module of SPICE
text, whose devices it can't see, is its error. Its one item is the
block's MOS capacitors (`ITEM`), its value their gate area in um^2, each
device's finger width times its length, fingers and multiplier, summed,
against the figure, which it must not exceed; its `context` names how many
there are and the largest, "3 MOSFETs wired as capacitors, the largest
X1:M2, 36 um^2". A circuit without one has no finding. The answer says
whether it runs: by its figure (`limits`); one that is unchecked the report
lists without a finding."""

from __future__ import annotations

from collections.abc import Iterator, Mapping, Sequence
from dataclasses import dataclass

from ledare.circuit import circuit_pb2
from ledare.pdk import signoff_pb2
from ledare.quantity import quantity
from ledare.signoff import items, report_pb2

HAZARD = "mos_capacitor_area"

# The one item, as a block lists it.
ITEM = "MOS capacitors"


class MosCapacitorError(ValueError):
    """The check can't see a device of the circuit."""


@dataclass(frozen=True)
class Capacitor:
    """A MOSFET wired as a capacitor: the device, as an item names it
    (`items.device`), and its gate area in um^2."""

    device: str
    area_um2: float


# The dummies that each module's cell draws, by the module's name
# (`Geometry.dummies`).
Dummies = Mapping[str, Sequence[circuit_pb2.Device]]


def findings(
    package: circuit_pb2.Package,
    hazard: signoff_pb2.MosCapacitorArea,
    dummies: Dummies | None = None,
) -> list[report_pb2.SignoffFinding]:
    """The MOS capacitors' finding of the circuit `package`, its top module
    the block's, with its cells' `dummies`: their gate area together against
    the figure, whether or not it exceeds it; none where the circuit has
    none, or the PDK doesn't answer the hazard by its figure. Raises a
    MosCapacitorError where a module is SPICE text."""
    if hazard.WhichOneof("answer") != "limits":
        return []
    found = capacitors(package, dummies)
    if not found:
        return []
    total = sum(c.area_um2 for c in found)
    figure = quantity.value_in(hazard.limits.at_most, "um^2")
    # The largest, and of those as large, the first by name.
    largest = min(found, key=lambda c: (-c.area_um2, c.device))
    count = (
        "1 MOSFET wired as a capacitor,"
        if len(found) == 1
        else f"{len(found)} MOSFETs wired as capacitors, the largest"
    )
    return [
        report_pb2.SignoffFinding(
            hazard=HAZARD,
            item=ITEM,
            value=total,
            limit=figure,
            ratio=total / figure,
            unit="um^2",
            source=hazard.source,
            guideline=hazard.guideline,
            context=f"{count} {largest.device}, {area(largest.area_um2)} um^2",
        )
    ]


def area(um2: float) -> str:
    """An area in um^2 as a finding's context says it: whole above 1000,
    so that no area prints in an exponent's form, else to four
    figures."""
    return f"{um2:.0f}" if um2 >= 1000 else f"{um2:.4g}"


def held(package: circuit_pb2.Package, dummies: Dummies | None = None) -> int:
    """How many MOSFETs of the circuit `package`, with its cells' `dummies`,
    the check holds: each wired as a capacitor, at every level
    (`capacitors`)."""
    return len(capacitors(package, dummies))


def capacitors(
    package: circuit_pb2.Package, dummies: Dummies | None = None
) -> list[Capacitor]:
    """Each MOSFET of the circuit `package` wired as a capacitor, its drain
    and source on one net and its gate on another, of its top module and of
    the modules that it places, at every level, and of the `dummies` of
    each module's cell, by its item, with its gate area. Raises a
    MosCapacitorError on a module of SPICE text."""
    modules = {m.name: m for m in package.modules}
    top = modules[package.top]
    found = _walk(modules, dummies or {}, top, (), {})
    return sorted(found, key=lambda c: c.device)


def _walk(
    modules: Mapping[str, circuit_pb2.Module],
    dummies: Dummies,
    module: circuit_pb2.Module,
    path: tuple[str, ...],
    outer: Mapping[str, tuple[tuple[str, ...], str]],
) -> Iterator[Capacitor]:
    """The capacitors of `module` and of its cell's `dummies`, placed by
    the instances `path`, whose ports are on `outer`'s nets, each a net of
    the block's own module or of a placed module that no port joins to one,
    by the path of its instances."""
    if module.WhichOneof("body") != "netlist":
        what = f"{'/'.join(path)}, a module of" if path else "the block is"
        raise MosCapacitorError(
            f"{what} SPICE text ({module.name}), whose devices the check can't see"
        )

    def net(name: str) -> tuple[tuple[str, ...], str]:
        return outer.get(name, (path, name))

    for device in (*module.netlist.devices, *dummies.get(module.name, ())):
        if device.WhichOneof("kind") != "mosfet":
            continue
        m = device.mosfet
        if net(m.d) == net(m.s) != net(m.g):
            area_nm2 = m.finger_width_nm * m.length_nm
            area_nm2 *= max(m.fingers, 1) * max(m.multiplier, 1)
            yield Capacitor(items.device(path, device.name), area_nm2 / 1e6)
    for instance in module.netlist.instances:
        yield from _walk(
            modules,
            dummies,
            modules[instance.module],
            (*path, instance.name),
            {c.port: net(c.net) for c in instance.connections},
        )
