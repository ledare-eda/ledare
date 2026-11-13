"""Deterministic clearance between independently placed shape sets."""

from collections.abc import Sequence
from dataclasses import dataclass

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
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
    Shapes of its net may join it instead, if it `joins` them. A projected
    top plate (`plate`) allows only disjoint or enclosing shapes."""

    shape: Shape
    space: int
    joins: bool
    # A top plate's projection, not a conductor: no edge of the other
    # shape may lie under it, whatever the net. Coincident edges are fine.
    plate: bool = False

    def clears(self, rect: Rect, space: int = 0) -> bool:
        """Whether `rect` respects this keep-out. A projection needs no gap."""
        if self.plate:
            return not rect.overlaps(self.shape.rect) or rect.contains(self.shape.rect)
        least = max(space, self.space)
        return rect.squared_distance(self.shape.rect) >= least * least


def plate_obstacles(tech: Tech, shapes: Sequence[Shape]) -> list[Obstacle]:
    """A capacitor's top plate as a keep-out on each no-straddle layer.
    These are constraints, never shapes to draw or connect."""
    if not any(c.no_straddle for c in tech.rules.capacitors):
        return []
    return [
        Obstacle(Shape(layer, shape.rect, shape.net), 0, False, True)
        for rules in tech.rules.capacitors
        for shape in shapes
        if shape.layer == rules.plate
        for layer in rules.no_straddle
    ]


def plate_problems(tech: Tech, shapes: Sequence[Shape]) -> list[str]:
    """Shapes whose edges lie under a top plate, including its own nets."""
    problems = []
    for obstacle in plate_obstacles(tech, shapes):
        for shape in shapes:
            if shape.layer == obstacle.shape.layer and not obstacle.clears(shape.rect):
                problems.append(
                    f"{shape.layer} {shape.rect} ({shape.net}) has an edge under "
                    f"a MIM top plate at {obstacle.shape.rect}; "
                    "keep it outside, or enclosing the whole plate"
                )
    return problems


def capacitor_spaces(tech: Tech, shapes: Sequence[Shape]) -> dict[Shape, int]:
    """Bottom plates' spacing to unrelated metal on their layer."""
    spaces: dict[Shape, int] = {}
    for rules in tech.rules.capacitors:
        plates = [s.rect for s in shapes if s.layer == rules.plate]
        if not plates:
            continue
        for shape in shapes:
            if shape.layer == rules.bottom and any(
                shape.rect.overlaps(plate) for plate in plates
            ):
                spaces[shape] = max(spaces.get(shape, 0), rules.space_nm)
    return spaces


def obstacles_of(tech: Tech, shapes: Sequence[Shape]) -> list[Obstacle]:
    """`shapes`, with the space other shapes on their layers keep from them,
    of whatever net, where the layout places shapes: the layer's drawn
    space (`Tech.drawn_space`, the PDK's least or Ledare's relaxed figure
    beyond it); more from wide metal, on PDKs with a rule for it; and the capacitor rules' from a MIM capacitor's bottom plate (a
    shape on its metal under a top plate), which its own net may join.
    Also its top plates' projections onto the no-straddle layers
    (`plate_obstacles`), with no margin, which allow enclosing shapes."""
    bottom = capacitor_spaces(tech, shapes)
    obstacles = []
    for shape in shapes:
        space = layer_space(tech, shape.layer, shape.layer)
        if shape.layer in tech.metals:
            space = tech.drawn_space(shape.layer)
        if not tech.is_cut(shape.layer):
            width = min(shape.rect.width, shape.rect.height)
            space = max(space, tech.wide_space(shape.layer, width))
        obstacles.append(Obstacle(shape, max(space, bottom.get(shape, 0)), True))
    return obstacles + plate_obstacles(tech, shapes)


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
                if o.plate or other.plate:
                    if not same or (o.plate and other.plate):
                        continue
                    projection, metal = (o, other) if o.plate else (other, o)
                    if not projection.clears(metal.shape.rect):
                        need = max(need, a.x1 - other.shape.rect.x0)
                    continue
                space = max(between, o.space, other.space) if same else between
                if not space:
                    continue
                b = other.shape.rect
                if b.y0 < a.y1 + space and a.y0 < b.y1 + space:
                    need = max(need, a.x1 + space - b.x0)
    return need
