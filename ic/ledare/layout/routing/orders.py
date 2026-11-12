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
    every shape of each from every shape of the next. A segment's shapes are
    its own and its ends' pads; with ``own``, as the orders that the
    lowering completes are, its own alone
    (decisions/authored_routing.md, "A picture's layout completes its
    orders in the lowering's solve")."""

    direction: Literal["left_to_right", "bottom_to_top", "top_to_bottom"]
    items: tuple[str, ...]
    name: str = ""
    layers: tuple[str, ...] = ()
    own: bool = False

    @property
    def axis(self) -> Literal["x", "y"]:
        return "x" if self.direction == "left_to_right" else "y"

    def edges(self) -> tuple[tuple[str, str], ...]:
        items = self.items[::-1] if self.direction == "top_to_bottom" else self.items
        return tuple(zip(items, items[1:]))

    def label(self, index: int) -> str:
        """How the lowering names the order, at ``index`` among the graph's,
        in its constraints' reasons, each ``<label>: a below b``: a picture's
        orders are named ``order.<a>.<b>`` already, others ``order <name>``,
        and one without a name by its index."""
        if self.name.startswith("order."):
            return self.name
        return f"order {self.name}" if self.name else f"orders[{index}]"


def left_to_right(items: Sequence[str]) -> SpatialOrder:
    return SpatialOrder("left_to_right", tuple(items))


def bottom_to_top(items: Sequence[str]) -> SpatialOrder:
    return SpatialOrder("bottom_to_top", tuple(items))


def top_to_bottom(items: Sequence[str]) -> SpatialOrder:
    return SpatialOrder("top_to_bottom", tuple(items))
