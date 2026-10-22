"""Local spatial orders on routing objects; list order is not routing priority."""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass
from typing import Literal


@dataclass(frozen=True)
class SpatialOrder:
    """Items in order along an axis. With ``layers``, the order separates
    only the items' shapes on the same one of those layers, and any of their
    shapes from a layerless object: where they face. Without, it separates
    every shape of each from every shape of the next."""

    direction: Literal["left_to_right", "bottom_to_top", "top_to_bottom"]
    items: tuple[str, ...]
    name: str = ""
    layers: tuple[str, ...] = ()

    @property
    def axis(self) -> Literal["x", "y"]:
        return "x" if self.direction == "left_to_right" else "y"

    def edges(self) -> tuple[tuple[str, str], ...]:
        items = self.items[::-1] if self.direction == "top_to_bottom" else self.items
        return tuple(zip(items, items[1:]))


def left_to_right(items: Sequence[str]) -> SpatialOrder:
    return SpatialOrder("left_to_right", tuple(items))


def bottom_to_top(items: Sequence[str]) -> SpatialOrder:
    return SpatialOrder("bottom_to_top", tuple(items))


def top_to_bottom(items: Sequence[str]) -> SpatialOrder:
    return SpatialOrder("top_to_bottom", tuple(items))
