"""The units of a cell's PDK resistors and MIM capacitors, each of a
device of its module, as fingers.py recognises its MOSFETs' fingers.

passive_shapes.py finds the strips and plates among each placed cell's
shapes, as the descriptor's layout rules draw them, for the matching
test and the electromigration check alike. A strip's device is the
resistor of the cell's module between its heads' nets; a plate's, the
capacitor of the module from the top plate's net to its bottom plate's.
`units` finds every unit of a cell and of the cells placed in it, flat,
where it is in the cell, from the cell as drawn, not from what the code
that drew it says it drew, so that the matching test, which measures them
(ledare/signoff/matching/matching.py), doesn't trust the code it checks.

A unit is an error if no device of its module is on its nets, or more
than one is: parallel devices on the same nets can't be told apart, but
for dummies, devices whose two ends are one net, which are told apart by
their size, and pooled where they are of one size, as which of them a
unit is matters to nothing. So is a device, or a pool of dummies, of
which the cell has other than its multipliers of units. The shapes of
cells drawn elsewhere (external GDS) aren't known, so neither are their
units.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import Literal

from ledare.circuit import circuit_pb2
from ledare.layout import passive_shapes
from ledare.layout.cell import Cell, Shape
from ledare.layout.geometry import Rect, Region, Transform, Within
from ledare.layout.passive_shapes import Direction, Side
from ledare.pdk import pdk_pb2

Kind = Literal["resistor", "capacitor"]


class UnitError(ValueError):
    """Shapes of a cell that aren't units of one device, or devices with
    other than their multiplier of units in the cell. `problems` lists them
    all."""

    def __init__(self, cell: str, problems: list[str]) -> None:
        super().__init__(
            f"{cell}: its passives aren't the schematic's resistors and "
            "capacitors:\n  " + "\n  ".join(problems)
        )
        self.problems = problems


@dataclass(frozen=True)
class Unit:
    """A strip of a PDK resistor, or a top plate of a MIM capacitor, where
    it is in the cell (nm)."""

    # The path of instances that the unit's cell is placed by, as
    # `Cell.flat` names it: "" for the cell's own, "X1/X3" two levels down.
    path: str
    # The module of the unit's cell, which the cell is named after.
    module: str
    # The device, a resistor or a capacitor of `module`; of a pool of
    # dummies, the first of them by name.
    device: str
    kind: Kind
    # A strip's body, between its heads, or a capacitor's top plate.
    body: Rect
    # Which way a strip's current runs; None for a plate.
    direction: Direction | None
    # The side of a strip's body that its device's terminal a is on: left
    # or right of one along x, below or above one along y. None for a
    # plate, or a device whose two ends are one net.
    a_side: Side | None
    # The cuts in each of a strip's heads, from its start's to its end's;
    # () for a plate.
    contacts: tuple[int, ...]
    # The layer of a strip's heads, the conductor that it is made of, as
    # its resistor layout draws it; "" for a plate.
    head: str
    # How its body lies against the n-wells: in them, out of them, or
    # across an edge of one.
    well: Within
    # The connected n-well that holds its body, by the index of its first
    # shape among the cell's (`Region`); None where it lies in none.
    region: int | None
    # The conductors that lie over it: every one over a strip (None); those
    # above a plate, bottom up.
    over: tuple[str, ...] | None
    # Whether `device` is a dummy: its two ends are one net.
    dummy: bool

    @property
    def name(self) -> str:
        """The device, with its path: "R1", "X1/R1"."""
        return f"{self.path}/{self.device}" if self.path else self.device

    @property
    def length(self) -> int:
        """A strip's length, along its current; a plate's extent along y."""
        return self.body.width if self.direction == "x" else self.body.height

    @property
    def width(self) -> int:
        """A strip's width, across its current; a plate's extent along x."""
        return self.body.height if self.direction == "x" else self.body.width


def units(
    cell: Cell, package: circuit_pb2.Package, rules: pdk_pb2.LayoutRules
) -> list[Unit]:
    """Every resistor's strip and capacitor's top plate of finished `cell`
    and of the cells placed in it, flat, by path and then from the bottom
    left; `package` has the modules of the circuit, which the cells are
    named after, and `rules` the PDK's layout rules, which say how its
    passives are drawn. Raises a UnitError listing every shape that isn't a
    unit of exactly one device or pool of dummies, and every device or pool
    of a cell whose units there are other than its multipliers."""
    modules = {module.name: module for module in package.modules}
    flat = list(cell.flat())
    wells = Region(s.rect for _, s in flat if s.layer == "nwell")
    by_path: dict[str, list[Shape]] = defaultdict(list)
    for path, shape in flat:
        by_path[path].append(shape)
    heads = {r.head for r in rules.resistors}
    cuts = {c.name for c in rules.cuts if heads & set(c.below)}
    above = _above(rules)
    found: list[Unit] = []
    problems: list[str] = []
    placements = _placements(cell)
    for path, placed in cell.walk():
        if placed.external is not None:
            continue
        # The plates that the cell placed at `path` turns a quarter in its
        # own frame (`Cell.turned`), where the cell stands them, and whether
        # its placement turns it a quarter more: a plate whose turns, the two
        # together, are a quarter is read across, its width along y.
        placement = placements[path]
        recorded = {
            placement.rect(p): r.device for r in placed.turned for p in r.plates
        }
        quarter = placement.rotation % 180 != 0
        module = modules.get(placed.name)
        where = f"{path} ({placed.name})" if path else placed.name
        if module is None:
            problems.append(f"{where}: the circuit has no module {placed.name}")
            continue
        resistors = {
            d.name: d.pdk_resistor
            for d in module.netlist.devices
            if d.WhichOneof("kind") == "pdk_resistor"
        }
        capacitors = {
            d.name: d.pdk_capacitor
            for d in module.netlist.devices
            if d.WhichOneof("kind") == "pdk_capacitor"
        }
        pools = _pools(resistors) | _pools(capacitors)
        shapes = by_path[path]
        own: list[Unit] = []
        strips, wrong = passive_shapes.strips(shapes, rules)
        problems += [
            f"{where}: resistor body at {shapes[k].rect}: {p}" for k, p in wrong
        ]
        for strip in strips:
            body = shapes[strip.body].rect
            a, b = shapes[strip.start[0]].net, shapes[strip.end[0]].net
            size = (
                (body.height, body.width)
                if strip.direction == "x"
                else (body.width, body.height)
            )
            device = _device(
                {n for n, r in resistors.items() if {r.a, r.b} == {a, b}},
                {n: (r.width_nm, r.length_nm) for n, r in resistors.items()},
                pools,
                size,
                f" (between {a} and {b})",
                "resistor",
                a == b,
            )
            if isinstance(device, str):
                problems.append(f"{where}: resistor body at {body}{device}")
                continue
            (name,) = device
            r = resistors[name]
            first, second = passive_shapes.ENDS[strip.direction]
            a_side: Side | None = None
            if r.a != r.b:
                a_side = first if a == r.a else second
            contacts = tuple(
                sum(
                    1
                    for s in shapes
                    if s.layer in cuts
                    and any(shapes[h].rect.contains(s.rect) for h in end)
                )
                for end in (strip.start, strip.end)
            )
            own.append(
                Unit(
                    path,
                    placed.name,
                    name,
                    "resistor",
                    body,
                    strip.direction,
                    a_side,
                    contacts,
                    shapes[strip.start[0]].layer,
                    *wells.lying(body),
                    None,
                    r.a == r.b,
                )
            )
        plates, wrong = passive_shapes.plates(shapes, rules)
        problems += [
            f"{where}: top plate of {shapes[k].net} at {shapes[k].rect} is {p}"
            for k, p in wrong
        ]
        for plate in plates:
            top, bottom = shapes[plate.top], shapes[plate.bottoms[0]]
            # Its width and length in its device's own frame, by which a
            # dummy's pool is found, as its schematic states them.
            across = (top.rect in recorded) != quarter
            sized = (
                (top.rect.height, top.rect.width)
                if across
                else (top.rect.width, top.rect.height)
            )
            device = _device(
                {
                    n
                    for n, c in capacitors.items()
                    if (c.a, c.b) == (top.net, bottom.net)
                },
                {n: (c.width_nm, c.length_nm) for n, c in capacitors.items()},
                pools,
                sized,
                f" (from {top.net} to {bottom.net})",
                "capacitor",
                top.net == bottom.net,
            )
            if isinstance(device, str):
                problems.append(f"{where}: top plate at {top.rect}{device}")
                continue
            (name,) = device
            # A plate that a record of a turn names is that device's, or of
            # its pool: one read as another's has a wrong record.
            named = recorded.get(top.rect)
            if named is not None and pools.get(named, named) != name:
                problems.append(
                    f"{where}: top plate at {top.rect} is {named}'s, as the cell "
                    f"records its turn, but is read as {name}'s, of another size "
                    "in its own frame"
                )
                continue
            own.append(
                Unit(
                    path,
                    placed.name,
                    name,
                    "capacitor",
                    top.rect,
                    None,
                    None,
                    (),
                    "",
                    *wells.lying(top.rect),
                    above.get(top.layer, ()),
                    capacitors[name].a == capacitors[name].b,
                )
            )
        problems += _miscounted(where, own, resistors, capacitors, pools)
        found += own
    if problems:
        raise UnitError(cell.name, problems)
    found.sort(key=lambda u: (u.path, u.body.y0, u.body.x0))
    return found


def _miscounted(
    where: str,
    own: Sequence[Unit],
    resistors: Mapping[str, circuit_pb2.PdkResistor],
    capacitors: Mapping[str, circuit_pb2.PdkCapacitor],
    pools: Mapping[str, str],
) -> list[str]:
    """The devices of a cell, each pool of dummies as one, whose units in
    `own` are other than their multipliers, each in words."""
    counts: dict[str, int] = defaultdict(int)
    for unit in own:
        counts[unit.device] += 1
    expected: dict[str, int] = defaultdict(int)
    members: dict[str, list[str]] = defaultdict(list)
    for name, multiplier in [
        *((n, r.multiplier) for n, r in resistors.items()),
        *((n, c.multiplier) for n, c in capacitors.items()),
    ]:
        first = pools.get(name, name)
        expected[first] += multiplier
        members[first].append(name)
    problems: list[str] = []
    for name, multiplier in sorted(expected.items()):
        if counts[name] != multiplier:
            what = "unit" if multiplier == 1 else "units"
            who = " and ".join(sorted(members[name]))
            has = "have" if len(members[name]) > 1 else "has"
            problems.append(
                f"{where}: {who} {has} {multiplier} {what} in the schematic but "
                f"{counts[name]} in the cell"
            )
    return problems


def _pools(
    devices: Mapping[str, circuit_pb2.PdkResistor]
    | Mapping[str, circuit_pb2.PdkCapacitor],
) -> dict[str, str]:
    """The dummies of `devices` that share their net and their size with
    another, by name, each with the first of its pool by name, which stands
    for them all."""
    pools: dict[tuple[str, int, int], list[str]] = defaultdict(list)
    for name, d in sorted(devices.items()):
        if d.a == d.b:
            pools[(d.a, d.width_nm, d.length_nm)].append(name)
    return {
        name: names[0] for names in pools.values() if len(names) > 1 for name in names
    }


def _placements(cell: Cell) -> dict[str, Transform]:
    """Where each cell placed in `cell`, at every level, stands in it, by
    its path as `Cell.walk` names it, "" for `cell` itself."""
    found = {"": Transform()}

    def placed(inside: Cell, path: str, transform: Transform) -> None:
        for instance in inside.instances:
            at = f"{path}/{instance.name}" if path else instance.name
            found[at] = instance.transform.then(transform)
            placed(instance.cell, at, found[at])

    placed(cell, "", Transform())
    return found


def _device(
    candidates: set[str],
    sizes: Mapping[str, tuple[int, int]],
    pools: Mapping[str, str],
    size: tuple[int, int],
    between: str,
    kind: str,
    dummies: bool,
) -> tuple[str] | str:
    """The device of a unit of `size` whose nets `candidates` are on: the
    one; of dummies, whose ends are one net (`dummies`), the one of its
    size, or the first of its pool where several are; or what is wrong
    with it, to follow the unit's place in an error."""
    if not candidates:
        return f"{between} is no {kind} of the module"
    if len(candidates) == 1:
        return (next(iter(candidates)),)
    names = " or ".join(sorted(candidates))
    if not dummies:
        return (
            f"{between} is {names}, which are on the same nets: the units of "
            f"parallel {kind}s can't be told apart"
        )
    sized = sorted(n for n in candidates if sizes[n] == size)
    if not sized:
        return f"{between} is {names}, none of them of its size"
    # Dummies of one net and one size are a pool, which its first stands for.
    return (pools.get(sized[0], sized[0]),)


def _above(rules: pdk_pb2.LayoutRules) -> dict[str, tuple[str, ...]]:
    """The conductors above each capacitor layout's top plate, by its
    layer, bottom up: its cut's, and those that cuts join above it."""
    stack: list[str] = []
    for cut in rules.cuts:
        if cut.above not in stack:
            stack.append(cut.above)
    found: dict[str, tuple[str, ...]] = {}
    for c in rules.capacitors:
        top = next((cut.above for cut in rules.cuts if cut.name == c.plate_cut), "")
        found[c.plate] = tuple(stack[stack.index(top) :]) if top in stack else ()
    return found
