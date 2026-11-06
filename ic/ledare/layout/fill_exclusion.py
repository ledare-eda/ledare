"""The foundry's fill kept out of a cell's MIM capacitors and of the areas
that its block states fill-sensitive, and out of nothing else
(decisions/layout_library.md, "A block states where the foundry's fill is
kept out, ...").

A PDK names its layers that keep fill out, if it has them: one that keeps
out its diffusion fill (`LayoutRules.fill_exclusion`, GF180MCU's NDMY),
and one that keeps out its poly and metal fill
(`LayoutRules.poly_metal_fill_exclusion`, GF180MCU's PMNDMY). The first
covers every MIM capacitor's bottom plate, which `passives` draws, and
both cover each area that a block states with `Layout.exclude_fill`, its
members' bounding box as drawn, which `Layout.finish` draws. A PDK asks
for them only where they are needed, as GF180MCU's DE.1 does ("only if
necessary"), so a block states each area with why.

`unexcluded` checks the cell as drawn, whoever drew it, as techniques.py
checks a routing's techniques: each layer covers what it is to cover, and
nothing else.
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass

from ic.ledare.layout import passive_shapes
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect, covered
from ic.ledare.pdk import pdk_pb2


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
        (rules.poly_metal_fill_exclusion, stated, "the areas that the block states"),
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
