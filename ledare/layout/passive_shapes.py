# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The strips of a PDK's resistors and the plates of its MIM capacitors
among a cell's shapes, as the descriptor's layout rules draw them
(`ResistorLayout` and `CapacitorLayout` in ledare/pdk/pdk.proto;
ledare/layout/devices/passives.py): what the electromigration check,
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
  whose shapes of its bottom plate's layer that overlap it by a positive
  area are all of one net; they need not enclose it (the fill's exclusion
  checks its own containment).

`strips` and `plates` return what they find, by the shapes' indices in
the sequence given, with what is wrong with every other body and top
plate, for each reader to report in its own words.

They are the crate `passive_shapes` (devices/passive_shapes.rs), which this
module calls through ledare.layout._core (proposals/layout_in_rust.md, step
3). They take exactly what they state: `shapes` a list or a tuple of
`Shape`s, each a list, tuple and `Shape` itself, read whole, and `rules` a
pdk_pb2 `LayoutRules`, as protobuf's serializer writes it (one whose bytes
don't decode and encode back to themselves is a ValueError); anything else
is a TypeError that names its type. Names are valid Unicode text: a lone
surrogate is a UnicodeEncodeError. The constants below are the words and
orders that the crate gives and its callers read.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Literal

from ledare.layout import _core
from ledare.layout.cell import Shape, Shapes
from ledare.pdk import pdk_pb2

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
    shapes: list[Shape] | tuple[Shape, ...], rules: pdk_pb2.LayoutRules
) -> tuple[list[Strip], list[tuple[int, str]]]:
    """Each strip of `shapes`, by the resistor layouts of `rules`, and each
    other body, by its index, with what is wrong with it."""
    return _core.passive_strips(shapes, rules)


def plates(
    shapes: list[Shape] | tuple[Shape, ...] | Shapes, rules: pdk_pb2.LayoutRules
) -> tuple[list[Plate], list[tuple[int, str]]]:
    """Each MIM capacitor's top plate of `shapes`, by the capacitor layouts
    of `rules`, over its bottom plate, and each other top plate, by its
    index, with what is wrong with it. A plate's bottom plate is the shapes
    of the bottom layer that overlap it by a positive area, which must all
    be of one net; they need not enclose it."""
    return _core.passive_plates(shapes, rules)
