"""Explicit physical transforms shared by retained constructions."""

from typing import Literal

from ic.ledare.layout.layout import LayoutError
from ic.ledare.layout.routing.graph import Direction

Transform = Literal["mirror_x", "mirror_y", "half_turn"]


def transformed(direction: Direction, transform: Transform) -> Direction:
    if transform not in ("mirror_x", "mirror_y", "half_turn"):
        raise LayoutError(f"unknown correspondence transform {transform}")
    if direction in ("left", "right") and transform in ("mirror_x", "half_turn"):
        return "left" if direction == "right" else "right"
    if direction in ("up", "down") and transform in ("mirror_y", "half_turn"):
        return "down" if direction == "up" else "up"
    return direction
