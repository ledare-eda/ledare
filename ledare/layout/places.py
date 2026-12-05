# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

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
import math
import threading
from collections import defaultdict
from collections.abc import Callable, Collection, Iterator, Mapping, Sequence
from typing import Literal, assert_never

from ledare.circuit import circuit_pb2, external_spice
from ledare.circuit import devices as circuit_devices
from ledare.circuit.external_spice import Spice
from ledare.layout import dummies, extracted_marks, fingers, names
from ledare.layout.cell import Cell
from ledare.layout.fingers import Finger
from ledare.pdk import pdk as pdk_lib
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


def extracted(
    spice: Spice,
    cell: Cell,
    package: circuit_pb2.Package,
    points: Mapping[str, tuple[int, int]] | None = None,
) -> list[Place]:
    """The places of the transistors of the extracted netlist `spice`,
    parsed (ledare/circuit/external_spice.py), each
    a finger of the drawn `cell` (finished, of `package`'s top module): the
    place of the finger whose channel holds the device's point, by its
    name in the netlist (`Place.instance`); a device in the channel of a
    dummy that the cell reports must be that dummy, and has no place.
    The points are `points`, of the extraction's typed result where it
    gives them (`extracted.of_extraction`), else the marks of `spice`'s
    comment lines. Raises a PlacesError if they aren't one to one, with
    their nets."""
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
    if points is None:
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
        expected = schematic[names.flat_name(finger.path, finger.device)]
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


_PassiveKind = Literal["pdk_capacitor", "pdk_resistor"]


@dataclasses.dataclass(frozen=True)
class _PassiveClass:
    """How an extracted card of a PDK resistor or capacitor cell gives its
    size (`SpiceGeometry` and `ResistorClass.fixed_width_nm`)."""

    kind: _PassiveKind
    width_param: str
    length_param: str
    fixed_width_nm: int


@dataclasses.dataclass(frozen=True)
class _PoolKey:
    """What an extracted passive card can't be told apart among: for a
    capacitor, its cell, top and bottom plates' nets in order, and size in
    nm; for a resistor, its cell, its two ends either way round, body net,
    and size in nm."""

    kind: _PassiveKind
    cell: str
    nets: tuple[str, ...]
    width_nm: int
    length_nm: int

    def describe(self) -> str:
        return (
            f"{self.cell} on {' '.join(self.nets)}, "
            f"{_size(self.width_nm, self.length_nm)}"
        )


@dataclasses.dataclass(frozen=True)
class _SchematicPassive:
    """A schematic resistor or capacitor of a cell that varies, with its
    path of instances, its flat netlist name, its pool key and multiplier."""

    path: str
    flat_name: str
    key: _PoolKey
    multiplier: int


def _um(nm: int) -> str:
    """Whole nanometers written in micrometers without losing precision."""
    whole, frac = divmod(abs(nm), 1000)
    sign = "-" if nm < 0 else ""
    if frac == 0:
        return f"{sign}{whole}"
    return f"{sign}{whole}.{frac:03d}".rstrip("0")


def _size(width_nm: int, length_nm: int) -> str:
    return f"{_um(width_nm)} by {_um(length_nm)} um"


def _nm(value: str, unit_m: float) -> int | None:
    """A length parameter read as LVS reads it (`lvs.rs`'s `nm`), in whole nm;
    None where `value` isn't a finite number of the grammar."""
    try:
        read = external_spice.number(value, 0)
    except external_spice.SpiceError:
        return None
    scaled = read * unit_m * 1e9
    if not math.isfinite(scaled):
        return None
    return round(scaled)


def _passive_classes(pdk: Pdk) -> dict[str, _PassiveClass]:
    """The PDK's resistor and capacitor classes, by schematic cell name."""
    classes: dict[str, _PassiveClass] = {}
    for resistor in pdk.descriptor.resistor_classes:
        classes[resistor.cell] = _PassiveClass(
            kind="pdk_resistor",
            width_param=resistor.spice.width,
            length_param=resistor.spice.length,
            fixed_width_nm=resistor.fixed_width_nm,
        )
    for capacitor in pdk.descriptor.capacitor_classes:
        classes[capacitor.cell] = _PassiveClass(
            kind="pdk_capacitor",
            width_param=capacitor.spice.width,
            length_param=capacitor.spice.length,
            fixed_width_nm=0,
        )
    return classes


def _card_size(
    card: external_spice.Card,
    spec: _PassiveClass,
    unit_m: float,
) -> tuple[tuple[int, int] | None, list[str]]:
    """The card's `(width_nm, length_nm)` from `spec` and `unit_m`, and any
    missing or unreadable parameter names."""
    params = {name.lower(): value for name, value in card.parameters.items()}
    missing: list[str] = []
    width_nm: int | None
    if spec.width_param:
        raw_w = params.get(spec.width_param.lower())
        width_nm = None if raw_w is None else _nm(raw_w, unit_m)
        if width_nm is None:
            missing.append(spec.width_param)
    elif spec.fixed_width_nm > 0:
        width_nm = spec.fixed_width_nm
    else:
        width_nm = None
        missing.append("width")

    length_nm: int | None
    if spec.length_param:
        raw_l = params.get(spec.length_param.lower())
        length_nm = None if raw_l is None else _nm(raw_l, unit_m)
        if length_nm is None:
            missing.append(spec.length_param)
    else:
        length_nm = None
        missing.append("length")

    if width_nm is None or length_nm is None:
        return None, missing
    return (width_nm, length_nm), []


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
    resistor's or a capacitor's unit dealt from its pool in the extracted
    netlist's order, Magic's order, as the netlist gives no place of them.

    Passives in the flat netlist are pooled among the schematic devices that
    an extracted card can't be told apart among: a capacitor by its cell,
    top and bottom plates' nets in order, and size in whole nm; a resistor
    by its cell, its two ends either way round, body net, and size in whole
    nm. Each pool's cards are dealt in netlist order to its schematic
    devices sorted by path, each as many as its multiplier, so every
    schematic unit index is dealt to one card and the pool keeps the same
    set of draws as before layout. Raises a PlacesError if a passive card
    lacks its class's width or length, has no candidate matching its plates'
    order or size, or a pool has another number of cards than its
    multipliers' sum."""
    simulation = pdk_lib.simulation_of(pdk)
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
    passive_classes = _passive_classes(pdk)
    pools: dict[_PoolKey, list[_SchematicPassive]] = defaultdict(list)
    schematic_passives: dict[str, _SchematicPassive] = {}
    passive_order: list[_SchematicPassive] = []
    for (path, proto), flat in zip(
        _devices(package), names.schematic_devices(package), strict=True
    ):
        kind = circuit_devices.which(proto)
        match kind:
            case "pdk_capacitor":
                cap = proto.pdk_capacitor
                if cap.cell not in varying:
                    continue
                key = _PoolKey(
                    kind="pdk_capacitor",
                    cell=cap.cell,
                    nets=flat.nets,
                    width_nm=cap.width_nm,
                    length_nm=cap.length_nm,
                )
                passive = _SchematicPassive(path, flat.name, key, cap.multiplier)
            case "pdk_resistor":
                res = proto.pdk_resistor
                if res.cell not in varying:
                    continue
                a, b, body = flat.nets
                ends = (a, b) if a <= b else (b, a)
                key = _PoolKey(
                    kind="pdk_resistor",
                    cell=res.cell,
                    nets=(*ends, body),
                    width_nm=res.width_nm,
                    length_nm=res.length_nm,
                )
                passive = _SchematicPassive(path, flat.name, key, res.multiplier)
            case (
                "mosfet"
                | "pdk_diode"
                | "ideal_resistor"
                | "ideal_capacitor"
                | "ideal_inductor"
                | "voltage_source"
                | "current_source"
                | "vcvs"
                | "vccs"
                | "switch"
                | None
            ):
                continue
            case _:
                assert_never(kind)
        pools[passive.key].append(passive)
        schematic_passives[passive.flat_name] = passive
        passive_order.append(passive)

    cards = {card.name: card for card in spice.cards}
    pool_cards: dict[_PoolKey, list[str]] = defaultdict(list)
    problems: list[str] = []
    for device, candidates in names.matched(spice, package, extracted_cells):
        if device.cell in mosfets or device.cell not in varying:
            continue
        spec = passive_classes.get(device.cell)
        if spec is None:
            problems.append(
                f"{device.name} ({device.describe()}): {device.cell} isn't a "
                f"resistor or capacitor class of {pdk.name}"
            )
            continue
        expected_terminals = 2 if spec.kind == "pdk_capacitor" else 3
        if len(device.nets) != expected_terminals:
            problems.append(
                f"{device.name} ({device.describe()}) has {len(device.nets)} "
                f"terminals, expected {expected_terminals}"
            )
            continue
        size, missing = _card_size(cards[device.name], spec, simulation.length_unit_m)
        if size is None:
            problems.append(
                f"{device.name} ({device.describe()}) has no {' or '.join(missing)}"
            )
            continue
        cand_passives = [
            schematic_passives[c.name]
            for c in candidates
            if c.name in schematic_passives
        ]
        if spec.kind == "pdk_capacitor":
            ordered_cands = [c for c in cand_passives if c.key.nets == device.nets]
            if not ordered_cands:
                problems.append(
                    f"{device.name} ({device.describe()}) has plates in the "
                    f"opposite order from "
                    f"{', '.join(sorted(c.path for c in cand_passives))}"
                )
                continue
        else:
            ordered_cands = cand_passives
        width_nm, length_nm = size
        sized = [
            c
            for c in ordered_cands
            if (c.key.width_nm, c.key.length_nm) == (width_nm, length_nm)
        ]
        if not sized:
            expected_sizes = ", ".join(
                _size(w, l)
                for w, l in sorted(
                    {(c.key.width_nm, c.key.length_nm) for c in ordered_cands}
                )
            )
            problems.append(
                f"{device.name} ({device.describe()}, {_size(width_nm, length_nm)}) "
                f"matches no candidate's size (schematic has {expected_sizes})"
            )
            continue
        pool_cards[sized[0].key].append(device.name)

    dealt: dict[str, list[str]] = {}
    for key, members in pools.items():
        ordered_members = sorted(members, key=lambda m: m.path)
        expected = sum(m.multiplier for m in ordered_members)
        instances = pool_cards.get(key, [])
        if len(instances) != expected:
            who = ", ".join(m.path for m in ordered_members)
            verb = "have" if len(ordered_members) > 1 else "has"
            unit_word = "unit" if expected == 1 else "units"
            problems.append(
                f"{who} {verb} {expected} {unit_word} in the schematic, but "
                f"{len(instances)} in the extracted netlist ({key.describe()})"
            )
            continue
        cursor = 0
        for member in ordered_members:
            dealt[member.path] = instances[cursor : cursor + member.multiplier]
            cursor += member.multiplier

    for member in passive_order:
        if member.path in dealt:
            found += [
                Unit(name, member.path, i, member.key.cell)
                for i, name in enumerate(dealt[member.path])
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
    cards: Spice | None = None,
    points: Mapping[str, tuple[int, int]] | None = None,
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
    error. Of a block of an extraction's typed result, the cards and the
    devices' points are `cards` and `points`, the extraction's
    (`extracted.of_extraction`), in place of `dut`'s module's text, parsed,
    and its marks."""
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
        if cards is not None:
            return cards
        return external_spice.parse(
            dut.module.name,
            dut.module.external_spice.spice,
            external_spice.vocabulary(pdk),
        )

    def find() -> Sequence[Place]:
        if is_extracted:
            return extracted(spice(), draw(), package, points)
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
