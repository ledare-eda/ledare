"""The foundry's fill kept out of a cell's MIM capacitors and of the areas
that its block states fill-sensitive, and out of nothing else
(decisions/layout_library.md, "A block states where the foundry's fill is
kept out, ...").

A PDK names its layers that keep fill out, if it has them: one that
covers every MIM capacitor's bottom plate, which `passives` draws, and the
stated areas (`LayoutRules.fill_exclusion`, GF180MCU's NDMY, its diffusion
fill's), and the others that cover only the stated areas
(`LayoutRules.stated_fill_exclusions`: GF180MCU's PMNDMY, its poly and
metal fill's; SKY130's waffle drops). A stated area is what a block states
with `Layout.exclude_fill`, its members' bounding box as drawn, which
`Layout.finish` draws. A PDK asks for them only where they are needed, as
GF180MCU's DE.1 does ("only if necessary"), so a block states each area
with why. A block that places blocks states theirs together where the PDK
asks areas near each other to be merged (GF180MCU's DE.4): its area is the
bounding box of theirs, over the gaps between them, where their own fill
doesn't stand (`reaching_fill`).

`unexcluded` checks the cell as drawn, whoever drew it, as techniques.py
checks a routing's techniques: each layer covers what it is to cover, and
nothing else.

The checks are the crate `fill_exclusion` (finish/fill_exclusion.rs),
which this module calls through ledare.layout._core (proposals/done/
layout_in_rust.md, step 3), giving it what it reads of the cell, its
blocks and the PDK's rules as plain data: `FillExclusion` and its
`written_problem`, which read whatever a block states, and `bottom_plates`
and `stated_areas`, which read the cell (passive_shapes.py, `Cell.flat`),
stay Python. The checks take exactly what they state: `shapes` `Shape`s,
or a finished cell's pairs of a str path and a `Shape`; `areas` pairs, each
exactly a tuple, of a `FillExclusion`, of a tuple of strs and a str, and a
`Rect`, whose words are the statement's own `str`; `cell` a `Cell`,
`instances` `Instance`s and `rules` a `LayoutRules`, each its class itself;
`areas` of `bridges` a list of `Rect`s; and `edges` and `rings` dicts of str
to int, each a dict itself, not a subclass or another mapping. Anything else
is a TypeError that names its type, calling nothing of it. Names are valid
Unicode text: a lone surrogate is a UnicodeEncodeError. A length is an int
of 64 bits, as no layout's is past them: past them, an OverflowError.
`crowded`'s corners are the decks' width and space checks as the crate
`cornered` computes them, exactly, a marker's side past 32 bits refused in
KLayout's words before anything is measured, as connectivity.py's
`cornered` refuses it.
"""

from __future__ import annotations

from collections.abc import Collection, Sequence
from dataclasses import dataclass

from ledare.layout import _core, passive_shapes
from ledare.layout.cell import Cell, Instance, Shape, Shapes
from ledare.layout.geometry import Rect
from ledare.pdk import pdk_pb2


@dataclass(frozen=True)
class FillExclusion:
    """An area that a block states fill-sensitive, by its members, devices
    of its schematic or blocks that it places, for `why`, the necessity
    that the PDK asks for (`Layout.exclude_fill`)."""

    members: tuple[str, ...]
    why: str

    def __str__(self) -> str:
        names = ", ".join(
            f'"{m}"' if isinstance(m, str) else repr(m) for m in self.members
        )
        return f"exclude_fill({names}, why={self.why!r})"


def written_problem(statement: FillExclusion) -> str:
    """What is wrong with `statement` as written, whatever it is stated
    on: no member, one that isn't a name or is named twice, or no reason;
    "" if nothing is."""
    if not statement.members or any(
        not isinstance(m, str) or not m or m.isspace() for m in statement.members
    ):
        return f"{statement}: name the devices or blocks whose area keeps the fill out"
    twice = sorted({m for m in statement.members if statement.members.count(m) > 1})
    if twice:
        return f"{statement}: names {' and '.join(twice)} twice"
    if not isinstance(statement.why, str) or not statement.why.strip():
        return (
            f"{statement}: say why the area keeps the fill out (why=...), as "
            "fill is kept out only where it is needed"
        )
    return ""


def bottom_plates(
    shapes: list[Shape] | tuple[Shape, ...] | Shapes, rules: pdk_pb2.LayoutRules
) -> list[Rect]:
    """The bottom plate of each MIM capacitor among `shapes`, by the
    capacitor layouts of `rules`: each shape of a capacitor layout's bottom
    plate layer, of a net, that encloses a top plate (`passive_shapes`),
    once, in the order of the shapes."""
    found, _ = passive_shapes.plates(shapes, rules)
    under = {
        k
        for plate in found
        for k in plate.bottoms
        if shapes[k].rect.contains(shapes[plate.top].rect)
    }
    return [shapes[k].rect for k in sorted(under)]


def unexcluded(
    shapes: Collection[Shape],
    rules: pdk_pb2.LayoutRules,
    areas: Sequence[tuple[FillExclusion, Rect]],
) -> list[str]:
    """What is wrong with the fill exclusions of a cell's own `shapes`, on
    the PDK whose layout rules are `rules`, given the areas that its block
    states, each with its statement: a MIM capacitor's bottom plate that the
    diffusion fill's exclusion doesn't cover, or a stated area that either
    exclusion doesn't; and a shape of either beyond what it is to cover.
    A layer that the PDK doesn't have holds nothing."""
    _rules(rules)
    shapes = list(shapes)
    # passive_shapes.py reads them first, for the bottom plates.
    for shape in shapes:
        if type(shape) is not Shape:
            raise TypeError(f"shapes must be Shapes, not {type(shape).__name__}")
    return _core.fill_unexcluded(
        shapes,
        rules.fill_exclusion,
        list(rules.stated_fill_exclusions),
        bottom_plates(shapes, rules),
        areas,
    )


def over_reserved(cell: Cell, edges: dict[str, int]) -> list[str]:
    """What of `cell`'s own shapes stands over a block that it places on a
    layer that the PDK fills and the block doesn't leave open
    (`Layout.leave_open`), where the block's own fill may be: inside its
    box, beyond the ring at its edge that its fill keeps clear, `edges`
    nm wide by layer (FillLayer.edge_nm), and beyond its own shapes and
    pins on that layer, from which its fill keeps the generator's space,
    and at which the cell joins it; and each two blocks that it places
    whose boxes overlap, of which either has fill of its own. So a parent
    routes over a block only on a layer that it leaves open, and beside it
    anywhere (fill.rs)."""
    _cell(cell)
    placed = [
        (
            i.name,
            i.cell.name,
            i.bbox,
            sorted(i.cell.opened()),
            i.transform,
            [shape for _, shape in i.cell.flat()],
            i.pins(),
        )
        for i in cell.instances
    ]
    return _core.fill_over_reserved(cell.shapes, placed, edges)


def open_over_blocks(cell: Cell, edges: dict[str, int]) -> list[str]:
    """Each layer that the PDK fills (`edges`' keys) that `cell` leaves
    open while a block that it places fills it: what places `cell` may
    route and fill over it there, so every block below must leave the
    layer open too, or its own fill would stand under that wiring. As
    each block was checked so when it finished, its own blocks' are
    open too, at every depth."""
    _cell(cell)
    # Not a block's box, which this doesn't read, and an empty block hasn't.
    placed = [(i.name, i.cell.name, sorted(i.cell.opened())) for i in cell.instances]
    return _core.fill_open_over_blocks(sorted(cell.opened()), placed, edges)


def stated_areas(instance: Instance, rules: pdk_pb2.LayoutRules) -> list[Rect]:
    """The areas that the block placed as `instance` states fill-sensitive,
    at whatever depth, where they are in the cell that places it: the
    shapes of the first layer that covers only stated areas, if the PDK has
    one."""
    if not rules.stated_fill_exclusions:
        return []
    layer = rules.stated_fill_exclusions[0]
    return [
        instance.transform.rect(shape.rect)
        for _, shape in instance.cell.flat()
        if shape.layer == layer
    ]


def bridges(areas: list[Rect], space: int) -> list[Rect]:
    """Where a statement of blocks alone draws the PDK's fill exclusions
    over `areas`, the areas that its members state as they stand: over the
    box of each cluster of them, an area or a cluster joining another where
    its box stands nearer the other's than `space`, the fill exclusion's
    (GF180MCU's DE.4, 20 um), transitively, until none does, a lone area
    near a cluster's box among them, as two boxes so near would break the
    rule between them; each cluster of more than one area, whose markers
    its box merges over the gaps between them. An area that stands the
    space from every other's box needs none, as its block's own exclusion
    covers it. Not one box over every member: a member far from the others
    would stretch it over what lies between, as another block's exclusion,
    which it then stands too near. The same however the areas are ordered:
    a join only grows a box, and keeps every join that it allowed."""
    return _core.fill_bridges(areas, space)


def crowded(
    shapes: Sequence[tuple[str, Shape]],
    areas: Sequence[tuple[FillExclusion, Rect]],
    rules: pdk_pb2.LayoutRules,
) -> list[str]:
    """What breaks the fill exclusion's space (GF180MCU's DE.4, 20 um) in a
    finished cell's `shapes`, each with the path of the instance that it is
    in ("" for the cell's own), as `Cell.flat` gives them, its statements'
    `areas` among them: every shape on the PDK's fill exclusion that the
    cell and the blocks that it places draw, the placed blocks', the
    statements' boxes and the cell's own devices' alike, merged and
    netless, as the decks read the layer, and measured as their space check
    does, with a Euclidean metric,
    notches within one piece included: two shapes that face each other
    along x or along y across a gap under the space that what is drawn
    doesn't all cover (`connectivity.facing_gap`), and the merged layer
    meeting itself corner to corner under it (`connectivity.cornered`), as
    `finish` measures a net's notches. So a U whose mouth is 19.995 um
    breaks it, as the deck finds it (drc/gf180mcuD/deck_test.py's
    `test_de4_notch`), and a statement's box that already spans two
    blocks' areas leaves no gap between them. Each names the statement
    whose box is one of the two, or the instances whose markers they are.
    Nothing on a PDK without the layer. Not a block drawn elsewhere, an
    external GDS, whose shapes `Cell.flat` doesn't give: its markers are
    left to the block's DRC at sign-off, which reads the written GDS."""
    _rules(rules)
    layer = rules.fill_exclusion
    space = next((l.min_space_nm for l in rules.layers if l.name == layer), 0)
    return _core.fill_crowded(shapes, areas, layer, space)


def reaching_fill(
    areas: Sequence[tuple[FillExclusion, Rect]],
    instances: Collection[Instance],
    rules: pdk_pb2.LayoutRules,
    rings: dict[str, int],
) -> list[str]:
    """Each stated area of `areas` that reaches where a block among
    `instances` may stand its own fill: inside its box, beyond the areas
    that it states and the strips between them and its box's edge, or
    across a strip deeper, from the edge toward the area, than the least
    of the rings, `rings` nm by layer (FillLayer.edge_nm), that its fill
    keeps inside its box on the layers that it doesn't leave open. Over
    those, an area keeps from the block's fill what the block's own areas
    keep, and a parent merges its blocks' areas over the gaps between
    them."""
    _rules(rules)
    areas = list(areas)
    placed = []
    for instance in instances:
        _instance(instance)
        # A block's box, which an empty block hasn't, and the areas that it
        # states, each block's whole cell flat, are read only where a
        # statement may reach it, as the Python read them: each block's box
        # where any area is stated, in their order, as it read each before
        # it asked whether the area reached it.
        if areas:
            placed.append(
                (
                    instance.name,
                    instance.cell.name,
                    instance.bbox,
                    sorted(instance.cell.opened()),
                    stated_areas(instance, rules),
                )
            )
    return _core.fill_reaching(areas, placed, rings)


def _cell(cell: Cell) -> None:
    """A TypeError that names its type for a `cell` that isn't a `Cell`."""
    if type(cell) is not Cell:
        raise TypeError(f"cell must be a Cell, not {type(cell).__name__}")


def _instance(instance: Instance) -> None:
    """A TypeError that names its type for an `instance` that isn't an
    `Instance`."""
    if type(instance) is not Instance:
        raise TypeError(f"instances must be Instances, not {type(instance).__name__}")


def _rules(rules: pdk_pb2.LayoutRules) -> None:
    """A TypeError that names its type for `rules` that aren't a
    `LayoutRules`."""
    if type(rules) is not pdk_pb2.LayoutRules:
        raise TypeError(f"rules must be a LayoutRules, not {type(rules).__name__}")
