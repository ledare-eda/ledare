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
spans a block's boundary."""

from __future__ import annotations

import re
from collections.abc import Collection, Iterator, Mapping, Sequence
from dataclasses import dataclass
from types import MappingProxyType

from ledare.circuit import circuit_pb2
from ledare.layout import fingers as fingers_lib
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect, Transform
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
    recorded: Sequence[MatchedGroup],
    by_rows: Collection[str],
) -> PlacedGroups:
    """The matched groups of the blocks that `cell`, a layout of `block`
    unfinished, places, sorted by name: `recorded`, the rows' records of
    those that its rows of cells place, whose cells are the instances
    `by_rows`, and those of every other block that it places, at any
    depth, recognised in its own cell."""
    found = list(recorded)
    fingers = {m.member: len(m.channels) for g in recorded for m in g.held}
    for path, child, transform, name in _placed(cell, block, by_rows):
        _record(path, child, transform, name, found, fingers)
    found.sort(key=lambda g: g.group)
    return PlacedGroups(tuple(found), MappingProxyType(fingers))


@dataclass(frozen=True)
class _Child:
    """A block that a layout places by `Cell.place`, as the walk reads it:
    its cell and its schematic's block."""

    cell: Cell
    block: Block


def _placed(
    cell: Cell,
    block: Block,
    by_rows: Collection[str],
) -> Iterator[tuple[str, _Child, Transform, Mapping[str, str]]]:
    """Each block that `cell` places at any depth but those of `by_rows`,
    the rows of cells' cells, and the blocks inside them, which the rows
    record: its path ("XC", "X1/X3"), its cell and block, the transform that
    places it in `cell`, and its nets' names in `cell`'s, a port's by the
    net that its instance joins it to, at every depth, and any other by its
    path ("XC/tail"), as `Layout._flat` names them and the matching test
    measures a placed group. A subcell placed in `cell` is transparent: the
    blocks that it places stand at their own paths, and its own rows of
    cells place them, as the rows record."""
    yield from _walk(cell, block, by_rows, "", Transform(), MappingProxyType({}))


def _walk(
    cell: Cell,
    block: Block,
    by_rows: Collection[str],
    prefix: str,
    at: Transform,
    outer: Mapping[str, str],
) -> Iterator[tuple[str, _Child, Transform, Mapping[str, str]]]:
    def name(net: str) -> str:
        return outer.get(net, prefix + net) if net else ""

    connections = {
        i.name: {c.port: name(c.net) for c in i.connections}
        for i in block.module.netlist.instances
    }
    for instance in cell.instances:
        transform = instance.transform.then(at)
        if instance.cell.subcell:
            # Every block that a subcell places stands in a row of cells of
            # its own, which the rows record.
            continue
        if not prefix and instance.name in by_rows:
            continue
        # A cell that the schematic doesn't place, as a fill's, holds no
        # block's group.
        if instance.name not in block.blocks:
            continue
        child = block.instance(instance.name)
        names = MappingProxyType(connections.get(instance.name, {}))
        path = prefix + instance.name

        def named(net: str, names: Mapping[str, str] = names, path: str = path) -> str:
            return names.get(net, f"{path}/{net}") if net else ""

        yield (
            path,
            _Child(instance.cell, child),
            transform,
            MappingProxyType({net: named(net) for net in _nets(child.module)}),
        )
        yield from _walk(instance.cell, child, (), f"{path}/", transform, names)


def _nets(module: circuit_pb2.Module) -> set[str]:
    """Every net that `module`'s MOSFETs' terminals name."""
    return {
        net
        for d in module.netlist.devices
        if d.WhichOneof("kind") == "mosfet"
        for net in (d.mosfet.d, d.mosfet.g, d.mosfet.s, d.mosfet.b)
        if net
    }


def _record(
    path: str,
    child: _Child,
    transform: Transform,
    name: Mapping[str, str],
    found: list[MatchedGroup],
    fingers: dict[str, int],
) -> None:
    """Records the groups of `child`, the block at `path`, that a lowering
    holds, each MOSFET member with its gates, recognised among its cell's
    own shapes, where `transform` puts them, and its terminals' nets named
    by `name`."""
    module = child.block.module
    if child.cell.external is not None or not module.HasField("netlist"):
        return
    mosfets = {
        d.name: d.mosfet
        for d in module.netlist.devices
        if d.WhichOneof("kind") == "mosfet"
    }
    groups: list[tuple[list[str], bool, bool]] = []
    for intent in module.netlist.intents:
        if intent.WhichOneof("kind") != "match":
            continue
        geometry = intent.match.geometry
        unrelated = circuit_pb2.MatchGroup.NO_UNRELATED_CONDUCTORS in geometry
        equal = circuit_pb2.MatchGroup.EQUAL_METAL_COVERAGE in geometry
        if not (unrelated or equal):
            continue
        if sum(1 for m in intent.match.members if m in mosfets) < 2:
            continue
        groups.append((sorted(intent.match.members, key=_natural), unrelated, equal))
    if not groups:
        return
    # A dummy in place of a MOSFET of its name, as fingers.py recognises a
    # placed cell's fingers, so that a dummy's channel is no member's.
    dummies = {d.name: d.mosfet for d in child.cell.dummies}
    channels: dict[str, list[Rect]] = {}
    for device, channel in fingers_lib.channels(child.cell.shapes, mosfets | dummies):
        if device not in dummies:
            channels.setdefault(device, []).append(transform.rect(channel))
    for members, unrelated, equal in groups:
        held: list[MatchedMember] = []
        for member in members:
            mosfet = mosfets.get(member)
            if mosfet is None:
                continue
            fingers[f"{path}/{member}"] = mosfet.fingers * mosfet.multiplier
            nets = sorted(
                {name[n] for n in (mosfet.d, mosfet.g, mosfet.s, mosfet.b) if n}
            )
            held.append(
                MatchedMember(
                    f"{path}/{member}",
                    tuple(nets),
                    path.split("/")[0],
                    "",
                    tuple(
                        sorted(
                            channels.get(member, ()),
                            key=lambda r: (r.y0, r.x0, r.y1, r.x1),
                        )
                    ),
                )
            )
        found.append(
            MatchedGroup(
                f"{path}:{'/'.join(members)}",
                tuple(f"{path}/{m}" for m in members),
                unrelated,
                equal,
                tuple(held),
            )
        )


def _natural(name: str) -> list[tuple[int, str]]:
    """A key that orders names by their letters and numbers, as the
    matching test names a group's members: M9 before M10."""
    return [
        (int(part), "") if part.isdigit() else (-1, part)
        for part in re.split(r"(\d+)", name)
        if part
    ]
