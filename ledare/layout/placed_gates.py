"""The matched groups of the blocks that a layout places, each MOSFET
member with its gates where the layout puts them and its terminals' nets
in the layout's names, which `Layout.finish` checks a statement of the same
metal by its members' paths against and G13 keeps its metal off
(decisions/routing.md, "A statement of the same metal over a matched
group's gates, ..." and "A row of cells records the matched groups of the
blocks that it places, ...").

A block that a row of cells places, at any depth, and those that a
subcell's cell places, have the rows' records (`NativeRows.matched_groups`,
rows/matched.rs), as the rows finally stand. A block that a layout places
by `Cell.place` has none: its groups are recognised here, by the rule that
the rows' step applies, in the block's own cell, among the shapes that its
own drawing drew, in its own nets, against its own module's MOSFETs and
the dummies that its cell reports (`fingers.channels`), moved by the
transforms that place it, so that no finger of the layout's, nor another
block's, is taken for one of its own. The groups are those that the rows
record: of a module that asks for no unrelated conductors or for the same
metal, with two MOSFET members or more; groups are module-local, so none
spans a block's boundary.

`placed_groups` is the crate `placed_gates` (finish/placed_gates.rs), which
this module calls through ledare.layout._core (proposals/layout_in_rust.md,
step 3). It takes exactly the types that it states: `Cell`s and their
`Instance`s, the extension's, which hold their str name, `Transform` and
`Cell` exactly so (cell.py); a cell's
`instances`, `shapes` and `dummies` a list or a tuple of `Instance`s,
`Shape`s and the circuit's `Device`s, and its `subcell` a bool; a `Block`,
its own blocks exactly a dict of strs and its package the circuit's
`Package`, its instances' blocks and its module the circuit's `Module`;
`recorded` a
list or a tuple of the rows' `MatchedGroup`s, of a str group and a list or
a tuple of `MatchedMember`s, each of a str member and a list or a tuple of
channels; and `by_rows` a set, a frozenset, a dict, a list or a tuple of
strs, read whole before the walk. Anything else is a TypeError that names
its type. So nothing that the walk reads runs a caller's code, and nothing
changes during it: it reads each cell, instance and block when the Python
read it, a block's `blocks` by `in`, its `instance` and `module` by
`Block`'s own code, at any depth, by a stack of its own; a hierarchy that
places itself, which the Python's recursion never left, is a
RecursionError. Ledare's classes and protobuf's are as they are defined:
monkey-patching them is outside the contract, as for any binding. Names
are valid
Unicode text, and a member's name holds no numeric character but ASCII's
digits, as every netlist's names are: one with another is a ValueError,
where the Python's natural order read any decimal digit."""

from __future__ import annotations

from collections.abc import Collection, Iterator, Mapping
from dataclasses import dataclass
from types import MappingProxyType

from ledare.layout import _core
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.layout.rows.placed import MatchedGroup, MatchedMember
from ledare.schematic.schematic import Block

__all__ = ["PlacedGroups", "placed_groups"]


@dataclass(frozen=True)
class PlacedGroups:
    """The matched groups of the blocks that a layout places (``groups``),
    by name, and each MOSFET member's fingers times its multiplier, by its
    path (``fingers``), which its gates number where its cell draws it
    whole."""

    groups: tuple[MatchedGroup, ...] = ()
    fingers: Mapping[str, int] = MappingProxyType({})

    def gates(self) -> dict[str, tuple[tuple[Rect, ...], int]]:
        """Each MOSFET member's gates, by its path, with the number of
        its fingers, which they number where its cell draws it whole
        (`techniques.covered_gates`)."""
        return {
            m.member: (m.channels, self.fingers[m.member])
            for g in self.groups
            for m in g.held
        }

    def unrelated(
        self, waived: Collection[frozenset[str]] = ()
    ) -> Iterator[MatchedMember]:
        """Each MOSFET member of a group that asks for no unrelated
        conductors, whose gates G13 adds no other net's metal over, but of a
        group whose members, all of them, `waived` names, the layout's own
        waivers' (`allow_unrelated_conductors`), as its lowering doesn't
        keep its own routing off them either."""
        for group in self.groups:
            if group.no_unrelated_conductors and frozenset(group.members) not in waived:
                yield from group.held


def placed_groups(
    cell: Cell,
    block: Block,
    recorded: tuple[MatchedGroup, ...] | list[MatchedGroup],
    by_rows: set[str]
    | frozenset[str]
    | dict[str, object]
    | list[str]
    | tuple[str, ...],
) -> PlacedGroups:
    """The matched groups of the blocks that `cell`, a layout of `block`
    unfinished, places, sorted by name: `recorded`, the rows' records of
    those that its rows of cells place, whose cells are the instances
    `by_rows`, and those of every other block that it places, at any
    depth, recognised in its own cell (the crate `placed_gates`'s
    `placed_groups`)."""
    groups, fingers = _core.placed_groups(cell, block, recorded, by_rows)
    return PlacedGroups(groups, MappingProxyType(fingers))
