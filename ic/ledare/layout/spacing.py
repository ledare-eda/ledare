"""Deterministic clearance between independently placed shape sets."""

from collections.abc import Sequence
from dataclasses import dataclass

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.tech import Tech, TechError


def layer_space(tech: Tech, a: str, b: str) -> int:
    """The least space between shapes on layers `a` and `b` of different
    cells; 0 if the rules give none. Kept in `tech.spaces`: a lowering's
    proof asks it of every pair of shapes, millions on a large block (the
    low-offset OTA's picture on sky130A), and a pair of layers without a
    rule raises and catches TechError each time, which took a third of the
    lowering."""
    key = (a, b)
    found = tech.spaces.get(key)
    if found is None:
        found = tech.spaces[key] = _layer_space(tech, a, b)
    return found


def _layer_space(tech: Tech, a: str, b: str) -> int:
    if a == b:
        return tech.cut(a).space_nm if tech.is_cut(a) else tech.layer(a).min_space_nm
    spaces = [0]
    for layer, other in ((a, b), (b, a)):
        try:
            spaces.append(tech.space(layer, other))
        except TechError:
            pass
    return max(spaces)


@dataclass(frozen=True)
class Obstacle:
    """A shape, and the space other shapes on its layer must keep from it.
    Shapes of its net may join it instead, if it `joins` them."""

    shape: Shape
    space: int
    joins: bool


def obstacles_of(tech: Tech, shapes: Sequence[Shape]) -> list[Obstacle]:
    """`shapes`, with the space other shapes on their layers keep from them,
    of whatever net: the layer's; more from wide metal, on PDKs with a rule
    for it; and the capacitor rules' from a MIM capacitor's bottom plate (a
    shape on its metal under a top plate), which nothing else may join, as
    it would then be part of the plate."""
    plates = {
        rules.plate: [s.rect for s in shapes if s.layer == rules.plate]
        for rules in tech.rules.capacitors
    }
    obstacles = []
    for shape in shapes:
        space = layer_space(tech, shape.layer, shape.layer)
        if not tech.is_cut(shape.layer):
            width = min(shape.rect.width, shape.rect.height)
            space = max(space, tech.wide_space(shape.layer, width))
        joins = True
        for rules in tech.rules.capacitors:
            if shape.layer == rules.bottom and any(
                shape.rect.overlaps(plate) for plate in plates[rules.plate]
            ):
                space, joins = max(space, rules.space_nm), False
        obstacles.append(Obstacle(shape, space, joins))
    return obstacles


def clearance(tech: Tech, left: list[Shape], right: list[Shape]) -> int:
    """How far `right` must move right for its shapes to keep the rules'
    space from those of `left` (on one layer, see `obstacles`). Shapes
    closer together vertically than a rule's space keep it horizontally."""
    by_layer: dict[str, list[Obstacle]] = {}
    for o in obstacles_of(tech, right):
        by_layer.setdefault(o.shape.layer, []).append(o)
    need = 0
    for o in obstacles_of(tech, left):
        a = o.shape.rect
        for layer, obstacles in by_layer.items():
            between = layer_space(tech, o.shape.layer, layer)
            same = layer == o.shape.layer
            if not between and not same:
                continue
            for other in obstacles:
                space = max(between, o.space, other.space) if same else between
                if not space:
                    continue
                b = other.shape.rect
                if b.y0 < a.y1 + space and a.y0 < b.y1 + space:
                    need = max(need, a.x1 + space - b.x0)
    return need
