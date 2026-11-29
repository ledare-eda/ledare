# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Mismatch dealt by device: each device's random values in a Monte Carlo
sample depend on the sample's seed and the device's identity alone.

ngspice draws the models' mismatch from one sequence of random numbers, in
the order in which it expands the netlist's devices, and an extracted
netlist lists its fingers in Magic's order: a layout that keeps every
device but moves one deals the same numbers to other fingers, a fresh draw
of the whole sample. So Ledare deals them itself. A copy of each PDK's
models takes every random value of a cell that varies as an instance
parameter, `mm_<parameter>`, a standard normal value
(ledare/pdk/mismatch_models.py), and the netlist gives each device its
own, from a hash of the seed and the device's units:

* A unit is one of a device's parallel parts, each of which varies on its
  own: a MOSFET's finger, of `fingers` times `multiplier`, or one of a
  resistor's or a capacitor's `multiplier`. Its identity is the device's
  path of instances from the testbench ("DUT/X1/M1"), its index and the
  parameter: "DUT/X1/M1#3:vth0".
* An extracted netlist has a device per unit. A MOSFET finger's index is
  its rank among its device's fingers by the centre of its channel, y then
  x, as a netlist under a gradient writes them (`Block.places`); a
  resistor's or capacitor's, its rank among its device's units in the
  netlist (`Block.units`).
* A schematic's device is one instance for all its units, which the models
  give the mismatch of their whole area. Its value is its units' sum over
  the square root of their number: a standard normal value, which moves the
  device as its units' values move its units, to first order. So the same
  sample before and after layout differs by what the layout does, and a
  layout change that keeps a device keeps its values.

A cell whose models draw no mismatch varies in the copy too where Ledare
estimates its mismatch (`Estimated`, ledare/pdk/mismatch_estimates.py):
the copy multiplies its value by 1 + mm_<parameter> / sqrt(area n), and
the netlist writes mm_<parameter> as the estimate's coefficient, or the
block's own in its place, times the unit's value, so that the coefficient
reaches only the requests of circuits that have the cell; where the block
declines the estimate, it writes nothing, as for a dummy, so that the
units keep their nominal values.

Each value is written times `SIGN`, a parameter of the deck that each seed
sets to 1, which leaves it as it is, to the bit, and that the read-back of
what ngspice simulated sets to -1 to read the sample's circuit with every
dealt value negated (ledare/sim/readback.py), in one line rather than
one a value.
"""

from __future__ import annotations

import hashlib
import math
import threading
from collections.abc import Callable, Iterable, Sequence
from dataclasses import dataclass, field
from statistics import NormalDist

_NORMAL = NormalDist()

# The deck's parameter that each dealt value is written times: 1, and -1 in
# the read-back of a sample's circuit with every dealt value negated.
# Multiplying by 1 changes no double, so a sample is what it was.
SIGN = "ledare_sign"


def unit(device: str, index: int, parameter: str) -> str:
    """The identity of `parameter` of unit `index` of `device`, a path of
    instances from the testbench ("DUT/X1/M1")."""
    return f"{device}#{index}:{parameter}"


def normal(seed: int, identity: str) -> float:
    """The standard normal value of `identity` (`unit`) in Monte Carlo
    sample `seed`, from a hash of both, so that it depends on nothing else:
    a uniform value of 52 bits, which a double holds exactly, half a step
    from either end, strictly between 0 and 1."""
    digest = hashlib.blake2b(f"{seed}\0{identity}".encode(), digest_size=8).digest()
    bits = int.from_bytes(digest, "big") >> 12
    return _NORMAL.inv_cdf((bits + 0.5) / 2**52)


@dataclass(frozen=True)
class Draw:
    """The random value of an instance parameter: the sum of its units'
    standard normal values over the square root of their number, itself a
    standard normal value."""

    # The deck's parameter that holds it, "ledare_mm_17".
    parameter: str
    units: tuple[str, ...]

    def value(self, seed: int) -> float:
        """Rounded to 12 significant digits, which the deck writes, so that
        a difference in the last bit of a machine's libm doesn't change a
        request and its cache key."""
        total = math.fsum(normal(seed, u) for u in self.units)
        return float(f"{total / math.sqrt(len(self.units)):.12g}")


@dataclass(frozen=True)
class Estimated:
    """Ledare's estimate of a mismatch that a cell's models don't draw,
    which a Monte Carlo sample's netlist deals: the copy of the models
    multiplies the cell's `parameter` by 1 + mm_<parameter> / sqrt(area n)
    (ledare/pdk/mismatch_models.py), and the netlist writes
    mm_<parameter> as `scale` times the unit's standard normal value, and
    n, how many units the instance is, as `parallel`; or, where the block
    declines the estimate, `scale` None, nothing, as for a dummy."""

    # The estimate's name, "estimated_resistor_mismatch".
    name: str
    # As the netlists name it, "ppolyf_u_1k".
    cell: str
    parameter: str
    parallel: str
    # The coefficient, A, that the samples deal, Ledare's or the block's
    # own in its place, in the netlists' unit of length: 3.47 % um is
    # 3.47e-08 where the unit is the meter. None where the block declines
    # the estimate.
    scale: float | None


@dataclass
class Dealer:
    """Gives each instance parameter that a netlist deals a parameter of the
    deck of its own, and keeps their draws in the order given; and keeps
    which of Ledare's estimates' cells the netlist has units of, by the
    estimate's name, whether it dealt them or, where the block declines the
    estimate, left them at their nominal values, and which cells whose
    mismatch the copy of the models adds (`MismatchCell.added`), so that a
    report can say which tests rest on each."""

    draws: list[Draw] = field(default_factory=list)
    estimates: set[str] = field(default_factory=set)
    added: set[str] = field(default_factory=set)

    def deal(self, units: Sequence[str], scale: float | None = None) -> str:
        """The expression of an instance parameter that `units` vary, times
        `SIGN`: "{ledare_sign*ledare_mm_17}", or with `scale`, an estimate's
        coefficient, "{ledare_sign*3.47e-08*ledare_mm_17}"."""
        if not units:
            raise ValueError("a draw needs at least one unit")
        draw = Draw(f"ledare_mm_{len(self.draws)}", tuple(units))
        self.draws.append(draw)
        if scale is None:
            return "{" + f"{SIGN}*" + draw.parameter + "}"
        return "{" + f"{SIGN}*{scale:.6g}*" + draw.parameter + "}"


@dataclass(frozen=True)
class Unit:
    """A device of an extracted netlist of a cell that varies: a unit of a
    schematic device (see the module's docstring)."""

    # Its SPICE instance in the netlist, "X4".
    instance: str
    # The schematic device, with the path of the instances it is in within
    # the block: "M1", "X1/M1".
    device: str
    index: int
    # The schematic device's cell, whose random parameters the unit takes
    # (the netlist may name it otherwise, as Magic extracts some
    # capacitors: `CapacitorClass.extracted_cell`).
    cell: str


class Units:
    """The units of an extracted block's devices of cells that vary, found
    when a Monte Carlo sample first asks for them (`units()`), once, also
    for simulations in parallel: finding them draws the block's layout, as
    `Places` does."""

    def __init__(self, find: Callable[[], Iterable[Unit]]) -> None:
        self._find = find
        self._lock = threading.Lock()
        self._found: tuple[Unit, ...] | None = None

    def __call__(self) -> tuple[Unit, ...]:
        with self._lock:
            if self._found is None:
                self._found = tuple(self._find())
            return self._found
