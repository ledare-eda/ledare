"""The places of a block's MOSFET fingers, for simulations under a gradient
across it (see ic/ledare/sim/gradient.py).

A finger's place is the centre of its channel, from the centre of the
block's cell. Before layout, the fingers are those that
ic/ledare/layout/fingers.py recognises in the cell that the block's layout
generator draws, in process, without PDK files. After layout, every finger
is a device of the extracted netlist, which says where Magic found a point
of its channel (`eda.device_points`); the device's place is that of the
drawn finger whose channel holds the point, which must be a finger of the
same schematic device, on the same nets. A device in no channel, two
devices in one, a device of other nets than its channel's, a device
without a point and a channel without a device are errors, which name
them: the extraction and the drawn
cell would then be of different layouts, or the gradient would shift
fingers where they aren't. The dummies that a cell reports (the rows'
dummy fingers at their ends) have no places: the schematic has none to
shift before layout, and after it, a device in a dummy's channel must be
that dummy, on its nets, but stays where it is, off and conducting
nothing, as a gradient's shift of it would change nothing that the
block does.

A block under test gets its places from `attach`, which finds them when a
simulation first asks for them, so that a spec whose tests use no gradient
doesn't draw the layout.
"""

from __future__ import annotations

import dataclasses
from collections.abc import Sequence
from typing import TypeVar

from google.protobuf.message import Message

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import dummies, eda, fingers, names
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.fingers import Finger
from ic.ledare.layout.layout import LayoutGenerator
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Block
from ic.ledare.sim.gradient import Place, Places, Polarity

P = TypeVar("P", bound=Message)


class PlacesError(ValueError):
    """An extracted netlist's devices aren't the drawn cell's fingers, one
    to one. `problems` lists them all."""

    def __init__(self, cell: str, problems: list[str]) -> None:
        super().__init__(
            f"{cell}: the extracted devices aren't the drawn fingers, one to one:\n  "
            + "\n  ".join(problems)
        )
        self.problems = problems


def _polarities(package: circuit_pb2.Package) -> dict[tuple[str, str], Polarity]:
    """The polarity of each MOSFET of `package`, by its module and name."""
    return {
        (module.name, device.name): (
            "pmos" if device.mosfet.polarity == circuit_pb2.PMOS else "nmos"
        )
        for module in package.modules
        if module.WhichOneof("body") == "netlist"
        for device in module.netlist.devices
        if device.WhichOneof("kind") == "mosfet"
    }


def _place(finger: Finger, cell: Cell, polarity: Polarity, instance: str = "") -> Place:
    box = cell.bbox
    return Place(
        device=finger.name,
        polarity=polarity,
        x=(finger.channel.x0 + finger.channel.x1 - box.x0 - box.x1) / 2,
        y=(finger.channel.y0 + finger.channel.y1 - box.y0 - box.y1) / 2,
        instance=instance,
    )


def drawn(cell: Cell, package: circuit_pb2.Package) -> list[Place]:
    """The places of the fingers of finished `cell` and of the cells placed
    in it, whose modules are `package`'s, from the cell's centre, but for
    the dummies that the cells report, which the schematic doesn't have."""
    polarity = _polarities(package)
    return [
        _place(f, cell, polarity[(f.module, f.device)])
        for f in fingers.fingers(cell, package)
        if not f.dummy
    ]


def _flat_name(finger: Finger) -> str:
    """The name of the device of `finger` in a flat netlist (`XX1.M1` for
    X1/M1; see `names.inside`)."""
    name = finger.device
    for instance in reversed(finger.path.split("/") if finger.path else []):
        name = names.inside(instance, name)
    return name


def extracted(spice: str, cell: Cell, package: circuit_pb2.Package) -> list[Place]:
    """The places of the transistors of the extracted netlist `spice`, each
    a finger of the drawn `cell` (finished, of `package`'s top module): the
    place of the finger whose channel holds the device's point, by its
    name in the netlist (`Place.instance`); a device in the channel of a
    dummy that the cell reports must be that dummy, and has no place.
    Raises a PlacesError if they aren't one to one, with their nets."""
    mosfets = names.mosfet_cells(package)
    schematic = {d.name: d for d in names.schematic_devices(package)}
    schematic |= {
        d.name: d for d in names.dummy_devices(package, dummies.by_module(cell))
    }
    devices = {
        d.name: d
        for d in names.extracted_devices(spice, names.flat_nets(package))
        if d.cell in mosfets
    }
    points = eda.device_points(spice)
    polarity = _polarities(package)
    found = fingers.fingers(cell, package)
    problems: list[str] = []
    places: list[Place] = []
    taken: dict[int, str] = {}
    for name, device in sorted(devices.items()):
        point = points.get(name)
        if point is None:
            problems.append(
                f"{name} ({device.describe()}): the netlist has no point of it"
            )
            continue
        x, y = point
        holding = [
            index
            for index, finger in enumerate(found)
            if finger.channel.x0 <= x < finger.channel.x1
            and finger.channel.y0 <= y < finger.channel.y1
        ]
        if len(holding) != 1:
            where = "no channel" if not holding else f"{len(holding)} channels"
            problems.append(
                f"{name} ({device.describe()}) at ({x / 1000:g}, {y / 1000:g}) um is "
                f"in {where}"
            )
            continue
        (index,) = holding
        finger = found[index]
        if index in taken:
            problems.append(
                f"{name} and {taken[index]} are both in {finger.name}'s channel at "
                f"{finger.channel}"
            )
            continue
        taken[index] = name
        expected = schematic[_flat_name(finger)]
        if device.key(mosfets) != expected.key(mosfets):
            problems.append(
                f"{name} ({device.describe()}) is in the channel of {finger.name} "
                f"({expected.describe()}) at {finger.channel}"
            )
            continue
        if finger.dummy:
            continue
        places.append(
            _place(finger, cell, polarity[(finger.module, finger.device)], name)
        )
    problems += [
        f"{finger.name}'s channel at {finger.channel} holds no device"
        for index, finger in enumerate(found)
        if index not in taken
    ]
    if problems:
        raise PlacesError(cell.name, problems)
    return places


def attach(dut: Block, layout: LayoutGenerator[P], parameters: P, pdk: Pdk) -> Block:
    """`dut` with the places of its fingers, found when a simulation first
    asks for them: from the cell that `layout` draws from `parameters` for
    `pdk`, and after layout, from the extracted netlist that `dut` is
    (`extracted.block`) too."""

    def find() -> Sequence[Place]:
        cell = layout(parameters, pdk)
        package = layout.schematic(parameters, pdk).package
        if dut.module.WhichOneof("body") == "external_spice":
            return extracted(dut.module.external_spice.spice, cell, package)
        if dut.name != package.top:
            raise ValueError(
                f"{dut.name} isn't the block that {layout.name} lays out, {package.top}"
            )
        return drawn(cell, package)

    return dataclasses.replace(dut, places=Places(find))
