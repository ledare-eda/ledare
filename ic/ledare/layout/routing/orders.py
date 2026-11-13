"""Local spatial orders on routing objects; list order is not routing priority."""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass, field, fields
from typing import Any, Literal


def without_empty_label(item: Any) -> str:
    """``item``'s repr, a dataclass's, leaving out its ``label`` where it is
    empty, as a graph's program prints it (`Graph.python`): a label shows
    only where its client sets one."""
    shown = ", ".join(
        f"{f.name}={getattr(item, f.name)!r}"
        for f in fields(item)
        if f.repr and (f.name != "label" or getattr(item, f.name))
    )
    return f"{type(item).__name__}({shown})"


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
    # How the lowering names the order in its constraints' reasons, as its
    # client gives it, a picture's ``order.<a>.<b>``; empty, the lowering's
    # own (`labelled`). How the client writes the order, not what it states:
    # no part of its equality, which the lowering matches orders by.
    label: str = field(default="", compare=False)

    def __repr__(self) -> str:
        return without_empty_label(self)

    @property
    def axis(self) -> Literal["x", "y"]:
        return "x" if self.direction == "left_to_right" else "y"

    def edges(self) -> tuple[tuple[str, str], ...]:
        items = self.items[::-1] if self.direction == "top_to_bottom" else self.items
        return tuple(zip(items, items[1:]))

    def labelled(self, index: int) -> str:
        """How the lowering names the order, at ``index`` among the graph's,
        in its constraints' reasons, each ``<label>: a below b``: by its
        ``label`` where its client gives one, else ``order <name>``, and one
        without a name by its index."""
        if self.label:
            return self.label
        return f"order {self.name}" if self.name else f"orders[{index}]"


def left_to_right(items: Sequence[str]) -> SpatialOrder:
    return SpatialOrder("left_to_right", tuple(items))


def bottom_to_top(items: Sequence[str]) -> SpatialOrder:
    return SpatialOrder("bottom_to_top", tuple(items))


def top_to_bottom(items: Sequence[str]) -> SpatialOrder:
    return SpatialOrder("top_to_bottom", tuple(items))
