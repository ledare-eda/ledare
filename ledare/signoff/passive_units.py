# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The units of a cell's PDK resistors and MIM capacitors, each of a
device of its module, as fingers.py recognises its MOSFETs' fingers.

passive_shapes.py finds the strips and plates among each placed cell's
shapes, as the descriptor's layout rules draw them, for the matching
test and the electromigration check alike. `units` finds every unit of a
cell and of the cells placed in it, flat, where it is in the cell, from
the cell as drawn, so that the matching test, which measures them
(ledare/signoff/matching/report.rs), doesn't trust the code it checks for
what it drew.

A placed cell that records the strips and plates that it draws, each with
its device (`Cell.passives`), gives each unit the device that it records
at the unit's rectangle, and that alone: the unit's nets, layers, and its
size and markers where the devices on its nets differ in them, are held
to the device, and a record that names a unit twice, names one that
isn't drawn, or leaves one out is an error. A placed cell that records
none, drawn before the record or built by hand, gives a strip's device by
its nets, the resistor of the cell's module between its heads' nets, and
a plate's, the capacitor of the module from the top plate's net to its
bottom plate's: a unit is an error if no device of its module is on its
nets, or more than one is, as parallel devices on the same nets can't be
told apart, but for dummies, devices whose two ends are one net, which
are told apart by their size, and pooled where they are of one size, as
which of them a unit is matters to nothing. Either way, so is a device,
or a pool of dummies, of which the cell has other than its multipliers of
units. The shapes of cells drawn elsewhere (external GDS) aren't known,
so neither are their units.

The units are the crate `passive_units`' (passive_units.rs), which `units`
calls through an extension of its own, `ledare.signoff._passive_units`,
with what it reads of the cell (`placed`), so that the matching test, which
reads them here, loads no sign-off check's crate; the routing over
resistors reads the crate within its own (proposals/done/layout_in_rust.md, step
15c).
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Collection
from dataclasses import dataclass
from typing import Literal, cast

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect, Transform, Within
from ledare.layout.passive_shapes import Direction, Side
from ledare.pdk import pdk_pb2
from ledare.signoff import _passive_units
from ledare.signoff.cell_tree import rect
from ledare.signoff.messages import serialized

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
    # dummies of a cell that records no units, the first of them by name.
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
    unit of exactly one device or pool of dummies, every way in which a
    cell's record of its units falls short, and every device or pool of a
    cell whose units there are other than its multipliers. The crate
    `passive_units` finds them (passive_units.rs), of what `placed` reads
    of the cell."""
    circuit = serialized(package, circuit_pb2.Package, "modules")
    held, wells = placed(cell, {module.name for module in package.modules})
    found = _passive_units.units(
        cell.name,
        held,
        wells,
        circuit,
        serialized(rules, pdk_pb2.LayoutRules, "resistors"),
        UnitError,
    )
    return [
        Unit(
            path,
            module,
            device,
            cast(Kind, kind),
            Rect(*body),
            cast(Direction | None, direction),
            cast(Side | None, a_side),
            tuple(contacts),
            head,
            cast(Within, well),
            region,
            tuple(over) if over is not None else None,
            dummy,
        )
        for (
            path,
            module,
            device,
            kind,
            body,
            (direction, a_side, contacts, head),
            (well, region),
            over,
            dummy,
        ) in found
    ]


_Box = tuple[int, int, int, int]
Placed = tuple[
    str,
    str,
    bool,
    list[tuple[_Box, str]],
    list[tuple[_Box, str]],
    list[tuple[str, _Box, str]],
]


def placed(
    cell: Cell, modules: Collection[str] | None = None
) -> tuple[list[Placed], list[_Box]]:
    """What the crate reads of finished `cell` and the cells placed in it,
    at every level, as `Cell.walk` names them, but those drawn elsewhere:
    each one's path, its name, whether its placement turns it a quarter,
    the plates whose turn it records (`Cell.turned`) and the strips and
    plates that it records drawing (`Cell.passives`), each where it is in
    `cell` with its device, and its shapes, flat, where they are in `cell`
    (`Cell.flat`); and the n-wells of them all. Of a cell whose name isn't
    among `modules`, where given, no records nor shapes, which the crate
    never reads, as the Python before it read none of them. Paths and names
    cross as UTF-8 text. It composes its own placements, as the Rust readers
    of a library's `Tree` don't (model/placed_passives.rs's `Walk`), because it
    reads a cell of Python's, not a library: to walk it so, `units` would
    write it as one (`Cell._library_bytes`, which wants a PDK's name) and the
    extension, which loads no sign-off check's crate, would read the cell's
    `Tree` as the sign-off program does (signoff/cells/matched.rs's
    `placed_of`). Either moves each cell to where its path's last placement
    stands (`_placements`)."""
    flat = list(cell.flat())
    wells = [rect(s.rect) for _, s in flat if s.layer == "nwell"]
    by_path: dict[str, list[tuple[str, _Box, str]]] = defaultdict(list)
    for path, shape in flat:
        by_path[path].append((shape.layer, rect(shape.rect), shape.net))
    placements = _placements(cell)
    held: list[Placed] = []
    for path, part in cell.walk():
        if part.external is not None:
            continue
        placement = placements[path]
        read = modules is None or part.name in modules
        turned = [
            (rect(placement.rect(p)), r.device)
            for r in (part.turned if read else ())
            for p in r.plates
        ]
        passives = [
            (rect(placement.rect(u.rect)), u.device)
            for u in (part.passives if read else ())
        ]
        held.append(
            (
                path,
                part.name,
                placement.rotation % 180 != 0,
                turned,
                passives,
                by_path.get(path, []) if read else [],
            )
        )
    return held, wells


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
