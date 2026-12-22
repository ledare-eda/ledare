# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Local spatial orders on routing objects; list order is not routing priority."""

from __future__ import annotations

from dataclasses import dataclass, field, fields
from typing import Any, Literal


def without_empty_label(item: Any) -> str:
    """``item``'s repr, a dataclass's, leaving out its ``label`` where it is
    empty and its ``meets`` where it is false: each shows only where set."""
    shown = ", ".join(
        f"{f.name}={getattr(item, f.name)!r}"
        for f in fields(item)
        if f.repr and (f.name not in ("label", "meets") or getattr(item, f.name))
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
    (decisions/routing.md, "Every layout completes its
    orders in the lowering's solve")."""

    direction: Literal["left_to_right", "bottom_to_top", "top_to_bottom"]
    items: tuple[str, ...]
    name: str = ""
    layers: tuple[str, ...] = ()
    own: bool = False
    # How the lowering names the order in its constraints' reasons, as its
    # client gives it, a picture's ``order.<a>.<b>``; empty, the lowering's
    # own (routing_ir.rs's `labelled`). How the client writes the order, not
    # what it states: no part of its equality, which the lowering matches
    # orders by.
    label: str = field(default="", compare=False)
    # Whether the two items, of one net, share at least their layer's least
    # width along the axis rather than keep apart (graph.proto's `meets`), as
    # an order that the lowering completes may.
    meets: bool = False

    def __repr__(self) -> str:
        return without_empty_label(self)

    @property
    def axis(self) -> Literal["x", "y"]:
        return "x" if self.direction == "left_to_right" else "y"

    def edges(self) -> tuple[tuple[str, str], ...]:
        items = self.items[::-1] if self.direction == "top_to_bottom" else self.items
        return tuple(zip(items, items[1:]))
