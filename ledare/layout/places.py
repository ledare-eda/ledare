"""The places of a block's MOSFET fingers, for simulations under a gradient
across it (see ledare/sim/gradient.py).

A finger's place is the centre of its channel, from the centre of the
block's cell. Before layout, the fingers are those that
ledare/layout/fingers.py recognises in the cell that the block's layout
generator draws: in a spec check, the cells that the block's layout action
drew, which the check reads; in a sweep, the cell drawn in process,
without PDK files. After layout, every finger
is a device of the extracted netlist, which says where Magic found a point
of its channel (`extracted_marks.device_points`); the device's place is that
of the drawn finger whose channel holds the point, which must be a finger of the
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
doesn't draw the layout or build its cell from the cells read.
"""

from __future__ import annotations

import dataclasses
import functools
import threading
from collections import defaultdict
from collections.abc import Callable, Collection, Iterator, Sequence

from ledare.circuit import circuit_pb2, external_spice
from ledare.circuit import devices as circuit_devices
from ledare.circuit.external_spice import Spice
from ledare.layout import dummies, extracted_marks, fingers, names
from ledare.layout.cell import Cell
from ledare.layout.fingers import Finger
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block
from ledare.sim.gradient import Place, Places, Polarity
from ledare.sim.mismatch import Unit, Units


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


def extracted(spice: Spice, cell: Cell, package: circuit_pb2.Package) -> list[Place]:
    """The places of the transistors of the extracted netlist `spice`,
    parsed (ledare/circuit/external_spice.py), each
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
    points = extracted_marks.device_points(spice.comments)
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


def _devices(
    package: circuit_pb2.Package,
) -> Iterator[tuple[str, circuit_pb2.Device]]:
    """The devices of `package`'s top module and of the modules it places,
    each with its path of instances ("X1/R1"), as `Place.device` names
    MOSFETs."""
    modules = {m.name: m for m in package.modules}

    def walk(
        module: circuit_pb2.Module, path: str
    ) -> Iterator[tuple[str, circuit_pb2.Device]]:
        for device in module.netlist.devices:
            yield f"{path}{device.name}", device
        for instance in module.netlist.instances:
            yield from walk(modules[instance.module], f"{path}{instance.name}/")

    return walk(modules[package.top], "")


def _path(flat: str) -> str:
    """The path of instances of a device that a flat netlist names `flat`
    (`names.inside`): "X1/X3/R1" for "XX1.XX3.R1"."""
    *instances, device = flat.split(".")
    return "/".join([*(i.removeprefix("X") for i in instances), device])


def units(
    spice: Spice,
    package: circuit_pb2.Package,
    pdk: Pdk,
    places: Sequence[Place],
    # Every program reaches it through `attach`, from `with_places` of
    # ledare/spec/dut/block.py, which states the estimates that its check
    # loaded.
    estimated: Collection[str] = (),
) -> list[Unit]:
    """Which unit of which schematic device of `package` each device of the
    extracted netlist `spice`, parsed, of a cell that varies is, those of
    `estimated` too, the cells whose mismatch Ledare estimates (see
    ledare/sim/mismatch.py): a MOSFET's finger by its rank among its
    device's fingers by its place (`extracted`'s `places`), y then x; a
    resistor's or a capacitor's unit by its rank among its device's in the
    netlist, Magic's order, as the netlist gives no place of them. Either
    rank matters only to the unit's own values: a device's units are
    alike and in parallel, so another order permutes their values and
    leaves the device as it was, to first order. Raises a PlacesError if a
    resistor or a capacitor is of no schematic device, or of several on the
    same nets, or a device has another number of units than the
    schematic's."""
    simulation = pdk.descriptor.simulation
    varying = {c.cell for c in simulation.mismatch_cells} | set(estimated)
    found: list[Unit] = []
    fingers: dict[str, list[Place]] = defaultdict(list)
    for place in places:
        fingers[place.device].append(place)
    cells = {
        path: getattr(d, d.WhichOneof("kind")).cell for path, d in _devices(package)
    }
    for device, its in sorted(fingers.items()):
        if cells[device] not in varying:
            continue
        ordered = sorted(its, key=lambda p: (p.y, p.x))
        found += [
            Unit(p.instance, device, i, cells[device]) for i, p in enumerate(ordered)
        ]
    extracted_cells = {
        c.extracted_cell: c.cell
        for c in pdk.descriptor.capacitor_classes
        if c.extracted_cell
    }
    mosfets = names.mosfet_cells(package)
    passives: dict[str, list[str]] = defaultdict(list)
    problems: list[str] = []
    for device, candidates in names.matched(spice, package, extracted_cells):
        if device.cell in mosfets or device.cell not in varying:
            continue
        if len(candidates) != 1:
            problems.append(
                f"{device.name} ({device.describe()}) can be any of "
                f"{', '.join(sorted(c.name for c in candidates))}, which a Monte "
                "Carlo sample can't tell apart"
            )
            continue
        passives[_path(candidates[0].name)].append(device.name)
    for path, device in _devices(package):
        kind = circuit_devices.which(device)
        if kind is None or not circuit_devices.KINDS[kind].unit_passive:
            continue
        part = getattr(device, kind)
        if part.cell not in varying:
            continue
        instances = passives.pop(path, [])
        if len(instances) != part.multiplier:
            problems.append(
                f"{path} has {part.multiplier} units in the schematic, but "
                f"{len(instances)} in the extracted netlist"
            )
            continue
        found += [Unit(name, path, i, part.cell) for i, name in enumerate(instances)]
    problems += [
        f"{', '.join(i)} of {path}: no such schematic device"
        for path, i in passives.items()
    ]
    if problems:
        raise PlacesError(package.top, problems)
    return found


def attach(
    dut: Block,
    cell: Callable[[], Cell],
    package: circuit_pb2.Package,
    pdk: Pdk,
    # Every program reaches it through `with_places` of
    # ledare/spec/dut/block.py, which states the estimates that its check
    # loaded.
    estimated: Collection[str] = (),
) -> Block:
    """`dut` with the places of its fingers, found when a simulation first
    asks for them: from the block's cell, which `cell` gives when it is
    first called (the cells that the block's layout action drew, read; or
    the cell that its layout generator draws), whose modules are
    `package`'s, the schematic's; and after layout, from the extracted
    netlist that `dut` is (`extracted.block`) too; and an extracted `dut`
    with its units, which a Monte Carlo sample deals its mismatch by (see
    ledare/sim/mismatch.py), those of the cells of `estimated`, whose
    mismatch Ledare estimates, too. `cell` is called once, for both. A cell
    or a `dut` before layout of another module than `package`'s top is an
    error."""
    lock = threading.Lock()
    cells: list[Cell] = []

    def draw() -> Cell:
        with lock:
            if not cells:
                made = cell()
                if made.name != package.top:
                    raise ValueError(
                        f"the cell is {made.name}, not the block's module, "
                        f"{package.top}"
                    )
                cells.append(made)
            return cells[0]

    is_extracted = dut.module.WhichOneof("body") == "external_spice"

    @functools.cache
    def spice() -> Spice:
        return external_spice.parse(
            dut.module.name,
            dut.module.external_spice.spice,
            external_spice.vocabulary(pdk.descriptor),
        )

    def find() -> Sequence[Place]:
        if is_extracted:
            return extracted(spice(), draw(), package)
        if dut.name != package.top:
            raise ValueError(
                f"{dut.name} isn't the block whose cell this is, {package.top}"
            )
        return drawn(draw(), package)

    def find_units() -> Sequence[Unit]:
        return units(spice(), package, pdk, found(), estimated)

    found = Places(find)

    return dataclasses.replace(
        dut, places=found, units=Units(find_units) if is_extracted else None
    )
