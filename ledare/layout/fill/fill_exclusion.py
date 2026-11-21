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
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass

from ledare.layout import connectivity, passive_shapes
from ledare.layout.cell import Cell, Instance, Shape
from ledare.layout.geometry import Rect, covered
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


def bottom_plates(shapes: Sequence[Shape], rules: pdk_pb2.LayoutRules) -> list[Rect]:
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
    shapes: Sequence[Shape],
    rules: pdk_pb2.LayoutRules,
    areas: Sequence[tuple[FillExclusion, Rect]],
) -> list[str]:
    """What is wrong with the fill exclusions of a cell's own `shapes`, on
    the PDK whose layout rules are `rules`, given the areas that its block
    states, each with its statement: a MIM capacitor's bottom plate that the
    diffusion fill's exclusion doesn't cover, or a stated area that either
    exclusion doesn't; and a shape of either beyond what it is to cover.
    A layer that the PDK doesn't have holds nothing."""
    problems: list[str] = []
    plates = [
        (f"the bottom plate at {rect}", rect) for rect in bottom_plates(shapes, rules)
    ]
    stated = [(f"{statement}'s area, {rect}", rect) for statement, rect in areas]
    for layer, covers, what in (
        (
            rules.fill_exclusion,
            [*plates, *stated],
            "MIM capacitors' bottom plates and the areas that the block states",
        ),
        *(
            (layer, stated, "the areas that the block states")
            for layer in rules.stated_fill_exclusions
        ),
    ):
        if not layer:
            continue
        drawn = [s.rect for s in shapes if s.layer == layer]
        for name, rect in covers:
            if not covered(rect, [r for r in drawn if r.overlaps(rect)]):
                problems.append(f"{layer} doesn't cover {name}")
        allowed = [rect for _, rect in covers]
        for rect in drawn:
            if not covered(rect, [r for r in allowed if r.overlaps(rect)]):
                problems.append(
                    f"{layer} at {rect} reaches beyond {what}, the only places "
                    "where the fill is kept out (state an area with "
                    "Layout.exclude_fill)"
                )
    return problems


def over_reserved(cell: Cell, edges: Mapping[str, int]) -> list[str]:
    """What of `cell`'s own shapes stands over a block that it places on a
    layer that the PDK fills and the block doesn't leave open
    (`Layout.leave_open`), where the block's own fill may be: inside its
    box, beyond the ring at its edge that its fill keeps clear, `edges`
    nm wide by layer (FillLayer.edge_nm), and beyond its own shapes and
    pins on that layer, from which its fill keeps the generator's space,
    and at which the cell joins it; and each two blocks that it places
    whose boxes overlap, of which either has fill of its own. So a parent
    routes over a block only on a layer that it leaves open, and beside it
    anywhere (fill.py)."""
    problems: list[str] = []
    for instance in cell.instances:
        box = instance.bbox
        reserved = set(edges) - instance.cell.opened()
        own: dict[str, list[Rect]] = {}
        for _, shape in instance.cell.flat():
            if shape.layer in reserved:
                own.setdefault(shape.layer, []).append(
                    instance.transform.rect(shape.rect)
                )
        for pin in instance.pins():
            own.setdefault(pin.layer, []).append(pin.rect)
        for shape in cell.shapes:
            if shape.layer not in reserved or not shape.rect.overlaps(box):
                continue
            # A strip by which G13 widens the cell's line over the block's
            # pin, tens of nm, keeps nearly the generator's space from the
            # block's fill, as the pin does; DRC holds what it takes of it.
            if shape.relaxed_strip:
                continue
            edge = edges[shape.layer]
            # A block narrower than twice the ring has no fill on the layer.
            if min(box.width, box.height) <= 2 * edge:
                continue
            inner = box.grown(-edge)
            if not shape.rect.overlaps(inner):
                continue
            inside = Rect(
                max(shape.rect.x0, inner.x0),
                max(shape.rect.y0, inner.y0),
                min(shape.rect.x1, inner.x1),
                min(shape.rect.y1, inner.y1),
            )
            near = [r for r in own.get(shape.layer, []) if r.overlaps(inside)]
            if covered(inside, near):
                continue
            problems.append(
                f"{shape.layer} at {shape.rect} is over {instance.name} "
                f"({instance.cell.name}), whose own fill is on {shape.layer}: "
                "route over a block on a layer that it leaves open "
                "(Layout.leave_open)"
            )
    placed = cell.instances
    for k, a in enumerate(placed):
        for b in placed[k + 1 :]:
            fills = (set(edges) - a.cell.opened()) | (set(edges) - b.cell.opened())
            if fills and a.bbox.overlaps(b.bbox):
                problems.append(
                    f"{a.name} ({a.cell.name}) and {b.name} ({b.cell.name}) overlap, "
                    "each with its own fill"
                )
    return problems


def open_over_blocks(cell: Cell, edges: Mapping[str, int]) -> list[str]:
    """Each layer that the PDK fills (`edges`' keys) that `cell` leaves
    open while a block that it places fills it: what places `cell` may
    route and fill over it there, so every block below must leave the
    layer open too, or its own fill would stand under that wiring. As
    each block was checked so when it finished, its own blocks' are
    open too, at every depth."""
    problems: list[str] = []
    for layer in sorted(cell.opened() & set(edges)):
        for instance in cell.instances:
            if layer not in instance.cell.opened():
                problems.append(
                    f"it leaves {layer} open, but {instance.name} "
                    f"({instance.cell.name}) has its own fill on {layer}, which "
                    "what places this cell could route over: leave it open in "
                    f"{instance.name} too (Layout.leave_open), or not here"
                )
    return problems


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


def _apart(a: Rect, b: Rect) -> float:
    """The Euclidean distance between `a` and `b`, 0 where they touch."""
    dx = max(0, b.x0 - a.x1, a.x0 - b.x1)
    dy = max(0, b.y0 - a.y1, a.y0 - b.y1)
    return (dx * dx + dy * dy) ** 0.5


def bridges(areas: Sequence[Rect], space: int) -> list[Rect]:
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
    found: list[list[Rect]] = [[a] for a in areas]
    while True:
        joined = next(
            (
                (i, j)
                for i in range(len(found))
                for j in range(i + 1, len(found))
                if _apart(Rect.bounding(found[i]), Rect.bounding(found[j])) < space
            ),
            None,
        )
        if joined is None:
            break
        i, j = joined
        found[i] = [*found[i], *found.pop(j)]
    return [Rect.bounding(c) for c in found if len(c) > 1]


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
    layer = rules.fill_exclusion
    space = next((l.min_space_nm for l in rules.layers if l.name == layer), 0)
    if not layer or not space:
        return []
    marked = [(path, s.rect) for path, s in shapes if s.layer == layer]
    rects = [r for _, r in marked]
    boxes = {rect: statement for statement, rect in areas}

    def name(k: int) -> str:
        path, rect = marked[k]
        if not path and rect in boxes:
            return f"the {layer} that {boxes[rect]} draws over its members' areas, at {rect}"
        return f"{layer} at {rect} of " + (path if path else "the cell's own")

    def holding(point: tuple[int, int]) -> int:
        """A shape at `point`, a statement's box before any other."""
        x, y = point
        at = [k for k, r in enumerate(rects) if r.x0 <= x <= r.x1 and r.y0 <= y <= r.y1]
        return min(at, key=lambda k: (not (not marked[k][0] and rects[k] in boxes), k))

    said = (
        f"under {layer}'s space, {space / 1000:g} um, which fill exclusions "
        "keep wherever they don't merge, a notch within one too"
    )
    problems: list[str] = []
    for i, a in enumerate(rects):
        for j in range(i + 1, len(rects)):
            found = connectivity.facing_gap(a, rects[j], space)
            if found is None or covered(
                found.strip, [r for r in rects if r.overlaps(found.strip)]
            ):
                continue
            problems.append(
                f"{name(i)} and {name(j)} face each other {found.gap / 1000:g} um "
                f"apart, {said}"
            )
    for meeting in connectivity.cornered(rects, 0, space):
        if meeting.kind != "space":
            continue
        problems.append(
            f"{name(holding(meeting.first))} and {name(holding(meeting.second))} "
            f"meet corner to corner {meeting.distance / 1000:.3f} um apart, {said}"
        )
    return list(dict.fromkeys(problems))


def reaching_fill(
    areas: Sequence[tuple[FillExclusion, Rect]],
    instances: Sequence[Instance],
    rules: pdk_pb2.LayoutRules,
    rings: Mapping[str, int],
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
    problems: list[str] = []
    for statement, area in areas:
        for instance in instances:
            box = instance.bbox
            if not area.overlaps(box):
                continue
            filled = [rings[layer] for layer in set(rings) - instance.cell.opened()]
            if not filled:
                continue
            ring = min(filled)
            own = stated_areas(instance, rules)
            allowed = list(own)
            for a in own:
                # Each strip with its depth, from the box's edge toward the
                # area: across x for the left and right ones, across y for
                # the bottom and top ones, whatever its length along it.
                for x0, y0, x1, y1, depth in (
                    (box.x0, a.y0, a.x0, a.y1, a.x0 - box.x0),
                    (a.x1, a.y0, box.x1, a.y1, box.x1 - a.x1),
                    (a.x0, box.y0, a.x1, a.y0, a.y0 - box.y0),
                    (a.x0, a.y1, a.x1, box.y1, box.y1 - a.y1),
                ):
                    if x0 < x1 and y0 < y1 and depth <= ring:
                        allowed.append(Rect(x0, y0, x1, y1))
            inside = Rect(
                max(area.x0, box.x0),
                max(area.y0, box.y0),
                min(area.x1, box.x1),
                min(area.y1, box.y1),
            )
            if not covered(inside, [r for r in allowed if r.overlaps(inside)]):
                problems.append(
                    f"{statement}'s area, {area}, reaches into {instance.name} "
                    f"({instance.cell.name}) where its own fill may stand: beyond "
                    "the areas that it states and the strips, no wider than its "
                    f"fill's ring, {ring / 1000:g} um, between them and its edge"
                )
    return problems
