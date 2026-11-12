"""Explicit physical transforms shared by retained constructions."""

from typing import Literal

from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.routing.graph import Direction, Side

Transform = Literal["mirror_x", "mirror_y", "half_turn"]


def transformed(direction: Direction, transform: Transform) -> Direction:
    if transform not in ("mirror_x", "mirror_y", "half_turn"):
        raise LayoutError(f"unknown correspondence transform {transform}")
    if direction in ("left", "right") and transform in ("mirror_x", "half_turn"):
        return "left" if direction == "right" else "right"
    if direction in ("up", "down") and transform in ("mirror_y", "half_turn"):
        return "down" if direction == "up" else "up"
    return direction


_TOWARDS: dict[Side, Direction] = {
    "top": "up",
    "bottom": "down",
    "left": "left",
    "right": "right",
}


def transformed_side(side: Side, transform: Transform) -> Side:
    """The cell's edge that ``side`` becomes: mirror_x swaps left and right,
    mirror_y top and bottom, and half_turn both."""
    direction = transformed(_TOWARDS[side], transform)
    return next(s for s, d in _TOWARDS.items() if d == direction)
