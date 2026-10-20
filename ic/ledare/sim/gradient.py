"""Gradients across a block: where its MOSFET fingers are, and how a netlist
shifts each finger under a gradient.

A process gradient changes a threshold voltage or a current factor steadily
with position across the die, so that devices far apart differ
systematically; common centroids and interdigitation are drawn to cancel
it. A block under test carries the places of its fingers (`Place`), which
aren't part of its circuit, as `Block.origin` isn't: before layout from its
drawn cell, after it from the extraction (ic/ledare/layout/places.py). A
condition may carry a `Gradient`, of one parameter of one polarity's
fingers, along a direction, about the cell's centre; the netlister then
gives each finger of that polarity, for the threshold, a source in series
with its gate, and for the current factor, an instance multiplier a
little below or above 1 (see `shifted`). Neither names anything inside a
PDK's subcircuits, and both leave the mismatch that a finger draws in a
Monte Carlo sample as it is. But a schematic's MOSFET of several fingers,
which a netlist under a gradient writes a finger at a time, draws a
mismatch per finger rather than one for the whole device: of the same
statistics, but other values, and as ngspice draws them in the order of
the instances' names, the devices named after its fingers draw other
values too. So under a gradient such a block's sample k is another
sample than without one; an extracted netlist's fingers, devices
already, keep theirs. See ic/ledare/docs/proposals/gradient.md.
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

_M_PER_NM = 1e-9


@dataclass(frozen=True)
class Place:
    """Where a MOSFET finger is: the centre of its channel, from the centre
    of its block's cell, in nm."""

    # The schematic MOSFET, with the path of the instances it is in, as
    # ic/ledare/layout/fingers.py names it: "M1", "X1/M1".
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

    def shift(self, place: Place) -> float:
        """The shift of the finger at `place`: of |Vth| in volts, or the
        fraction by which its current factor falls; 0 for a finger of the
        other polarity."""
        if place.polarity != self.polarity:
            return 0.0
        return self.size * (self.dx * place.x + self.dy * place.y) * _M_PER_NM

    def describe(self) -> str:
        unit = "V/m" if self.parameter == "threshold" else "/m"
        name = "threshold" if self.parameter == "threshold" else "current factor"
        return (
            f"{self.polarity.upper()} {name} gradient {self.size:g} {unit} along "
            f"({self.dx:g}, {self.dy:g})"
        )


@dataclass(frozen=True)
class Shifted:
    """A finger as a netlist writes it under a gradient (see `shifted`)."""

    # The nodes of its drain, gate, source and bulk.
    nodes: tuple[str, str, str, str]
    # The factor of its instance multiplier, `m`.
    scale: float
    # The lines of the sources that it needs, after its own.
    lines: tuple[str, ...]


def shifted(
    gradient: Gradient,
    place: Place,
    instance: str,
    nodes: tuple[str, str, str, str],
    *,
    gate: str | None = None,
    source: str | None = None,
) -> Shifted:
    """The finger at `place`, which is SPICE instance `instance` on `nodes`
    (drain, gate, source, bulk), under `gradient`.

    For the threshold, a source in series with its gate, of the finger's
    shift s: it lowers an NMOS finger's gate voltage by s, or raises a PMOS
    finger's, which acts on its current as a rise of |Vth| by s does. For
    the current factor, its instance multiplier scaled by 1 - b: at the
    same terminal voltages its current falls by b, with its
    transconductance and output conductance, and so do its charges, as
    they would with its width or its gate oxide's capacitance. A finger of
    the other polarity is as it was. The netlister supplies unused `gate`
    and voltage `source` names when the defaults are already in use.
    """
    if place.polarity != gradient.polarity:
        return Shifted(nodes, 1.0, ())
    shift = gradient.shift(place)
    if gradient.parameter == "current_factor":
        return Shifted(nodes, 1.0 - shift, ())
    d, g, s, b = nodes
    gate = gate if gate is not None else f"{instance}_gradient_gate"
    source = source if source is not None else f"V{instance}_gradient"
    sign = 1.0 if place.polarity == "nmos" else -1.0
    return Shifted(
        (d, gate, s, b),
        1.0,
        (f"{source} {g} {gate} DC {_number(sign * shift)}",),
    )


def _number(value: float) -> str:
    """A number as SPICE text, which round-trips exactly."""
    return repr(float(value))
