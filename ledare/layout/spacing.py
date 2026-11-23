"""Deterministic clearance between independently placed shape sets.

The spacing is computed in Rust, by the crate `spacing` (spacing.rs), which
this module calls through ledare.layout._core with the rules that its
`Tech` holds (proposals/done/rows_in_rust.md, step 6): this module returns its
answers as Python's values, `Obstacle`s of the shapes that it was given,
and keeps each pair of layers' space in `tech.spaces`.
"""

from collections.abc import Sequence
from dataclasses import dataclass

from ledare.layout import _core
from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech


def layer_space(tech: Tech, a: str, b: str) -> int:
    """The least space between shapes on layers `a` and `b` of different
    cells; 0 if the rules give none. Kept in `tech.spaces`: a lowering's
    proof asks it of every pair of shapes, millions on a large block (the
    low-offset OTA's picture on sky130A), and a dict's lookup costs less
    than a call through the extension."""
    key = (a, b)
    found = tech.spaces.get(key)
    if found is None:
        found = tech.spaces[key] = _core.layer_space(tech._core, a, b)
    return found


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


def _projections(
    shapes: Sequence[Shape], plates: list[tuple[str, int]]
) -> list[Obstacle]:
    """The top plates' projections that the Rust found, each a layer and
    the index of the plate among `shapes`."""
    return [
        Obstacle(Shape(layer, shapes[i].rect, shapes[i].net), 0, False, True)
        for layer, i in plates
    ]


def plate_obstacles(tech: Tech, shapes: Sequence[Shape]) -> list[Obstacle]:
    """A capacitor's top plate as a keep-out on each no-straddle layer.
    These are constraints, never shapes to draw or connect."""
    return _projections(shapes, _core.plate_obstacles(tech._core, shapes))


def plate_problems(tech: Tech, shapes: Sequence[Shape]) -> list[str]:
    """Shapes whose edges lie under a top plate, including its own nets."""
    return _core.plate_problems(tech._core, shapes)


def wide_stub_problems(tech: Tech, shapes: Sequence[Shape]) -> list[str]:
    """The narrow shapes of a piece of one net's metal that holds a shape
    wide both ways, on a layer whose decks hold a stub of wide metal to the
    wide metal's space (`Layer.wide_stubs`: within a halo, sky130A's m1.3a,
    m2.3a, m3.3c and m4.5a; whole, gf180mcuD's MT.2b), whose metal so held
    stands nearer another shape of the layer than that space, each in words
    that name it, the wide shape and the other shape (spacing.rs,
    `wide_stubs`)."""
    return _core.wide_stub_problems(tech._core, shapes)


def capacitor_spaces(tech: Tech, shapes: Sequence[Shape]) -> dict[Shape, int]:
    """Bottom plates' spacing to unrelated metal on their layer."""
    return {shapes[i]: space for i, space in _core.capacitor_spaces(tech._core, shapes)}


@dataclass(frozen=True)
class DeckPlate:
    """A MIM capacitor's bottom plate as its decks grow it from the drawn
    one (`CapacitorLayout.plate_reach_nm`): its `layer`, the capacitor's
    `space`, which every other shape of the layer keeps from it, whatever
    its net, and its `parts`, each a rectangle of the plate's metal within
    a top plate grown by the reach, with that reach (spacing.rs,
    `DeckPlate`)."""

    layer: str
    space: int
    parts: tuple[tuple[Rect, Rect], ...]


def deck_plates(tech: Tech, shapes: Sequence[Shape]) -> list[DeckPlate]:
    """The bottom plates of `shapes` as their decks grow them, of each
    capacitor whose descriptor gives a reach; none on a PDK whose
    capacitors give none (spacing.rs, `deck_plates`)."""
    return [
        DeckPlate(
            layer,
            space,
            tuple((Rect(*part), Rect(*reach)) for part, reach in parts),
        )
        for layer, space, parts in _core.deck_plates(tech._core, shapes)
    ]


def obstacles_of(tech: Tech, shapes: Sequence[Shape]) -> list[Obstacle]:
    """`shapes`, with the space other shapes on their layers keep from them,
    of whatever net, where the layout places shapes: the layer's drawn
    space (`Tech.drawn_space`, the PDK's least or Ledare's relaxed figure
    beyond it); more from wide metal, on PDKs with a rule for it; and the
    capacitor rules' from a MIM capacitor's bottom plate (a shape on its
    metal under a top plate), which its own net may join. Also its top
    plates' projections onto the no-straddle layers (`plate_obstacles`),
    with no margin, which allow enclosing shapes."""
    spaces, plates = _core.obstacles_of(tech._core, shapes, tech.least_rows)
    return [
        Obstacle(shape, space, True)
        for shape, space in zip(shapes, spaces, strict=True)
    ] + _projections(shapes, plates)


def clearance(tech: Tech, left: list[Shape], right: list[Shape]) -> int:
    """How far `right` must move right for its shapes to keep the rules'
    space from those of `left` (on one layer, see `obstacles`). Shapes
    closer together vertically than a rule's space keep it horizontally."""
    return _core.clearance(tech._core, left, right, tech.least_rows)
