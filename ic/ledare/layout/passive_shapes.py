"""The strips of a PDK's resistors and the plates of its MIM capacitors
among a cell's shapes, as the descriptor's layout rules draw them
(`ResistorLayout` and `CapacitorLayout` in ic/ledare/pdk/pdk.proto;
ic/ledare/layout/devices/passives.py): what the electromigration check,
which lets their currents in at their heads and plates, and the matching
test, which measures them as a matched group's units, both read, from the
shapes alone, so that they recognise the same devices alike.

* A strip is a shape of a resistor layout's body layer without a net, as
  it joins nothing, with shapes of that layout's head layer, of a net,
  touching it at each of two opposite ends: reaching its edge from outside
  along a stretch of it, which says which way its current runs. Heads on
  one end alone, on more than two sides, or of two nets on one end, are
  no strip's.
* A plate is a shape of a capacitor layout's top plate layer, of a net,
  over shapes of its bottom plate's layer of one net, which enclose it.

`strips` and `plates` return what they find, by the shapes' indices in
the sequence given, with what is wrong with every other body and top
plate, for each reader to report in its own words.
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass
from typing import Literal

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.pdk import pdk_pb2

# Which way a strip's current runs: along x, from a head on its left to one
# on its right, or along y, from below to above.
Direction = Literal["x", "y"]
Side = Literal["left", "right", "bottom", "top"]

# The ends of a strip that its heads are on, by the way its current runs:
# the first is its start.
ENDS: dict[Direction, tuple[Side, Side]] = {
    "x": ("left", "right"),
    "y": ("bottom", "top"),
}
SIDES: tuple[Side, ...] = ("left", "right", "bottom", "top")
# How problems name a side.
NAMES: dict[Side, str] = {
    "left": "left",
    "right": "right",
    "bottom": "lower end",
    "top": "upper end",
}


@dataclass(frozen=True)
class Strip:
    """A resistor's strip, by its shapes' indices: its body, and the heads
    on its start and on its end (`ENDS`), each end's of one net."""

    body: int
    direction: Direction
    start: tuple[int, ...]
    end: tuple[int, ...]


@dataclass(frozen=True)
class Plate:
    """A MIM capacitor's top plate and the shapes of its bottom plate under
    it, of one net, by their indices, the first lowest."""

    top: int
    bottoms: tuple[int, ...]


def strips(
    shapes: Sequence[Shape], rules: pdk_pb2.LayoutRules
) -> tuple[list[Strip], list[tuple[int, str]]]:
    """Each strip of `shapes`, by the resistor layouts of `rules`, and each
    other body, by its index, with what is wrong with it."""
    found: list[Strip] = []
    problems: list[tuple[int, str]] = []
    # Each body layer with the head layers of every layout that draws it.
    layers: dict[str, set[str]] = {}
    for r in rules.resistors:
        layers.setdefault(r.body, set()).add(r.head)
    for body_layer, head_layers in sorted(layers.items()):
        heads = [k for k, s in enumerate(shapes) if s.layer in head_layers and s.net]
        for k, shape in enumerate(shapes):
            if shape.layer != body_layer or shape.net:
                continue
            beside = {
                side: tuple(j for j in heads if _touching(shape.rect, side, shapes[j]))
                for side in SIDES
            }
            ends: list[Direction] = [
                d
                for d, (first, second) in ENDS.items()
                if beside[first] and beside[second]
            ]
            others = [side for side in SIDES if beside[side]]
            if len(ends) != 1 or len(others) != 2:
                names = [NAMES[side] for side in others] or ["no side"]
                where = (
                    ", ".join(names[:-1]) + " and " + names[-1]
                    if names[1:]
                    else names[0]
                )
                problems.append((k, f"heads on {where}, not on two opposite ends"))
                continue
            direction = ends[0]
            first, second = ENDS[direction]
            wrong = False
            for side in (first, second):
                nets = sorted({shapes[j].net for j in beside[side]})
                if len(nets) > 1:
                    problems.append(
                        (k, f"heads of {' and '.join(nets)} on its {NAMES[side]}")
                    )
                    wrong = True
                    break
            if not wrong:
                found.append(Strip(k, direction, beside[first], beside[second]))
    return found, problems


def plates(
    shapes: Sequence[Shape], rules: pdk_pb2.LayoutRules
) -> tuple[list[Plate], list[tuple[int, str]]]:
    """Each MIM capacitor's top plate of `shapes`, by the capacitor layouts
    of `rules`, over its bottom plate, and each other top plate, by its
    index, with what is wrong with it."""
    found: list[Plate] = []
    problems: list[tuple[int, str]] = []
    for plate_layer, bottom_layer in sorted(
        {(c.plate, c.bottom) for c in rules.capacitors}
    ):
        bottoms = [k for k, s in enumerate(shapes) if s.layer == bottom_layer and s.net]
        for k, shape in enumerate(shapes):
            if shape.layer != plate_layer or not shape.net:
                continue
            under = tuple(j for j in bottoms if shapes[j].rect.overlaps(shape.rect))
            nets = sorted({shapes[j].net for j in under})
            if len(nets) != 1:
                problems.append(
                    (
                        k,
                        f"over {' and '.join(nets) or 'no'} {bottom_layer} of a net, "
                        "its bottom plate, not one",
                    )
                )
                continue
            found.append(Plate(k, under))
    return found, problems


def _touching(body: Rect, side: Side, head: Shape) -> bool:
    """Whether `head` touches `body` on `side`: reaches its edge there from
    outside, along a stretch of it."""
    c, r = body, head.rect
    if side in ("left", "right"):
        along = min(r.y1, c.y1) - max(r.y0, c.y0) > 0
        return along and (
            r.x0 < c.x0 <= r.x1 if side == "left" else r.x0 <= c.x1 < r.x1
        )
    along = min(r.x1, c.x1) - max(r.x0, c.x0) > 0
    return along and (r.y0 < c.y0 <= r.y1 if side == "bottom" else r.y0 <= c.y1 < r.y1)
