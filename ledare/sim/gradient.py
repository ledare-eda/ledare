# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Gradients across a block: where its MOSFET fingers are, and the gradient
that a condition may carry, by which the deck compiler's netlist shifts each
finger (ledare/toolbox/ngspice/compile/gradient.rs).

A process gradient changes a threshold voltage or a current factor steadily
with position across the die, so that devices far apart differ
systematically; common centroids and interdigitation are drawn to cancel
it. A block under test carries the places of its fingers (`Place`), which
aren't part of its circuit, as `Block.origin` isn't: before layout from its
drawn cell, after it from the extraction (ledare/layout/places.py). A
condition may carry a `Gradient`, of one parameter of one polarity's
fingers, along a direction, about the cell's centre; the netlister then
gives each finger of that polarity, for the threshold, a source in series
with its gate, and for the current factor, an instance multiplier a little
below or above 1 (gradient.rs, `shifted`). Neither names anything inside a
PDK's subcircuits, and both leave the mismatch that a finger draws in a
Monte Carlo sample as it is. A schematic's MOSFET of several fingers,
which a netlist under a gradient writes a finger at a time, takes each
finger's own random values, whose sum is the whole device's, so it moves
alike to first order (see ledare/sim/mismatch.py); an extracted
netlist's fingers, devices already, keep theirs. See
docs/proposals/done/gradient.md.
"""

from __future__ import annotations

import math
import threading
from collections.abc import Callable, Iterable
from dataclasses import dataclass
from typing import Literal

Polarity = Literal["nmos", "pmos"]
# What a gradient changes: a finger's threshold voltage, or its current
# factor (its current at the same terminal voltages).
Parameter = Literal["threshold", "current_factor"]


@dataclass(frozen=True)
class Place:
    """Where a MOSFET finger is: the centre of its channel, from the centre
    of its block's cell, in nm."""

    # The schematic MOSFET, with the path of the instances it is in, as
    # ledare/layout/fingers.py names it: "M1", "X1/M1".
    device: str
    polarity: Polarity
    x: float
    y: float
    # In an extracted netlist, the SPICE instance that is the finger
    # ("X4"); "" in a schematic, whose MOSFETs a netlist under a gradient
    # writes a finger at a time.
    instance: str = ""


class Places:
    """The places of a block's MOSFET fingers, found when a simulation
    first asks for them (`places()`), once, also for simulations in
    parallel: finding them draws the block's layout."""

    def __init__(self, find: Callable[[], Iterable[Place]]) -> None:
        self._find = find
        self._lock = threading.Lock()
        self._found: tuple[Place, ...] | None = None

    def __call__(self) -> tuple[Place, ...]:
        with self._lock:
            if self._found is None:
                self._found = tuple(self._find())
            return self._found


@dataclass(frozen=True)
class Gradient:
    """A linear gradient across a block, about the centre of its cell, of
    one parameter of one polarity's fingers: a finger at r from the centre
    has its |Vth| raised by `size` (r . u) volts for the threshold, or its
    current factor lowered by that fraction for the current factor, where u
    is the direction (`dx`, `dy`). A negative size lowers |Vth| and raises
    the current factor. The other polarity's fingers stay as they are."""

    parameter: Parameter
    polarity: Polarity
    # The direction, a unit vector.
    dx: float
    dy: float
    # Per metre: volts for the threshold (10 is 10 uV/um, or 10 mV/mm), a
    # fraction for the current factor (10 is 1 %/mm).
    size: float

    def __post_init__(self) -> None:
        if abs(math.hypot(self.dx, self.dy) - 1) > 1e-9:
            raise ValueError(
                f"a gradient's direction is a unit vector, not ({self.dx}, {self.dy})"
            )

    def describe(self) -> str:
        unit = "V/m" if self.parameter == "threshold" else "/m"
        name = "threshold" if self.parameter == "threshold" else "current factor"
        return (
            f"{self.polarity.upper()} {name} gradient {self.size:g} {unit} along "
            f"({self.dx:g}, {self.dy:g})"
        )
