"""A finished cell's tree as sign-off's crates read it, as plain data
(proposals/layout_in_rust.md, step 15): each distinct cell once, the top
cell first, by its name, what a check reads of it (`record`), and the
cells that it places, each by its instance's name and its cell's index, so
that a cell placed many times crosses once. A Rust program builds the same
from the cells' message."""

from __future__ import annotations

from collections.abc import Callable
from typing import TypeVar

from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect

T = TypeVar("T")


def indexed(
    cell: Cell, record: Callable[[Cell], T]
) -> list[tuple[str, T, list[tuple[str, int]]]]:
    """`cell` and the cells that it places, at every level, each once, by
    its identity, `cell` first: its name, `record` of it, and its instances,
    by their names, with their cells' indices here."""
    index = {id(cell): 0}
    order = [cell]
    found: list[tuple[str, T, list[tuple[str, int]]]] = []
    for part in order:
        instances = []
        for instance in part.instances:
            child = instance.cell
            if id(child) not in index:
                index[id(child)] = len(order)
                order.append(child)
            instances.append((instance.name, index[id(child)]))
        found.append((part.name, record(part), instances))
    return found


def rect(r: Rect) -> tuple[int, int, int, int]:
    """A `Rect` as the crates take it, (x0, y0, x1, y1)."""
    return r.x0, r.y0, r.x1, r.y1
