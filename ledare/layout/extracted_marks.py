# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The comments that identify an extracted netlist and locate its devices.

`extraction.extract_parasitics` writes these marks; post-layout simulation and checks
read them without loading the programs that run DRC, LVS and extraction.
"""

from __future__ import annotations

import re
from collections.abc import Sequence
from dataclasses import dataclass

# The first line of an extracted netlist, which says which GDS it is of.
EXTRACTED_FROM = "* ledare: extracted from the GDS with sha256 "
# The lines of the problem with an extracted netlist's names, after
# EXTRACTED_FROM's (see `naming_error`).
UNNAMED = "* ledare: not named as the schematic: "
# A line per transistor of an extracted netlist, with a point of its
# channel (see `device_points`): "* ledare: device X4 at -9820 17420".
DEVICE = "* ledare: device "
# How many of an extracted netlist's transistors have an nrd or an nrs, as
# written, other than the wide-contact reading alone gives, the distance to
# the nearest cut over the width, as Ledare's estimate of the spreading
# along stretches that no cut reaches does, of how many, and the most that
# it adds to a terminal at the models' rsh (see `estimated_squares`):
# "* ledare: estimated squares 4 of 6, at most 0.0523 ohms a terminal".
ESTIMATED_SQUARES = "* ledare: estimated squares "
_ESTIMATED_COUNT = re.compile(r"(\d+) of (\d+), at most (\S+) ohms a terminal")
# How many squares of the block's own fill (ledare/layout/fill/fill.py) the
# extraction took out as floating conductors (ledare/layout/floating.py),
# and how many areas the block's cells state fill-sensitive, which keep the
# fill out, and the fill layers that it leaves open (see `own_fill`): "*
# ledare: own fill 1203 squares, 2 stated exclusions, open m3 m4".
OWN_FILL = "* ledare: own fill "
_OWN_FILL_COUNT = re.compile(
    r"(\d+) squares, (\d+) stated exclusions(?:, open (\S+(?: \S+)*))?"
)


@dataclass(frozen=True)
class EstimatedSquares:
    """Of an extracted netlist's transistors, how many have squares that
    rest on Ledare's estimate, of how many, and the most resistance, in
    ohms, that it adds to a terminal beyond the wide-contact reading."""

    estimated: int
    total: int
    ohms: float


def extracted_from(spice: str) -> str | None:
    """The SHA-256 of the GDS that the netlist `spice` was extracted from
    by `extraction.extract_parasitics`, or None if it doesn't say."""
    first = spice.split("\n", 1)[0]
    return (
        first.removeprefix(EXTRACTED_FROM) if first.startswith(EXTRACTED_FROM) else None
    )


def naming_error(spice: str) -> str | None:
    """Why the netlist `spice` from `extraction.extract_parasitics` doesn't name its
    nets as the schematic does, or None if it does."""
    problem = [
        line.removeprefix(UNNAMED)
        for line in spice.splitlines()[1:]
        if line.startswith(UNNAMED)
    ]
    return "\n".join(problem) if problem else None


def device_points(spice: str) -> dict[str, tuple[int, int]]:
    """A point of each transistor's channel in the netlist `spice` from
    `extraction.extract_parasitics`, in nm in the layout's cell, by the device's name
    ("X4"): where Magic says it is (see `extraction._points`). Every finger is a
    device of the extracted netlist, so the points say where its fingers
    are, which ledare/layout/places.py finds in the drawn cell."""
    found: dict[str, tuple[int, int]] = {}
    for line in spice.splitlines():
        if line.startswith(DEVICE):
            name, at, x, y = line.removeprefix(DEVICE).split()
            if at != "at":
                raise ValueError(f"not a device's point: {line}")
            found[name] = (int(x), int(y))
    return found


@dataclass(frozen=True)
class OwnFill:
    """Of an extracted netlist, how many squares of the block's own fill
    the extraction took out as floating conductors, how many areas the
    block's cells state fill-sensitive, and the fill layers that it leaves
    open, by name."""

    squares: int
    stated: int
    open: tuple[str, ...] = ()


def own_fill(spice: str) -> OwnFill | None:
    """What the netlist `spice` from `extraction.extract_parasitics` says
    of the block's own fill (`OWN_FILL`), or None if it says nothing."""
    for line in spice.splitlines():
        if line.startswith(OWN_FILL):
            match = _OWN_FILL_COUNT.fullmatch(line.removeprefix(OWN_FILL))
            if match is None:
                raise ValueError(f"not an own fill's line: {line}")
            opened = tuple(match.group(3).split()) if match.group(3) else ()
            return OwnFill(int(match.group(1)), int(match.group(2)), opened)
    return None


def own_fill_line(squares: int, stated: int, opened: Sequence[str] = ()) -> str:
    """The mark of `OwnFill(squares, stated, opened)`."""
    left = f", open {' '.join(opened)}" if opened else ""
    return f"{OWN_FILL}{squares} squares, {stated} stated exclusions{left}\n"


def estimated_squares_line(estimated: int, total: int, ohms: float) -> str:
    """The mark of `EstimatedSquares(estimated, total, ohms)`."""
    return f"{ESTIMATED_SQUARES}{estimated} of {total}, at most {ohms:.6g} ohms a terminal\n"


def estimated_squares(spice: str) -> EstimatedSquares | None:
    """How many of the transistors of the netlist `spice` from
    `extraction.extract_parasitics` have an nrd or an nrs that rests on
    Ledare's estimate of the spreading, where the wide-contact reading
    alone, the distance to the nearest contact over the width, would give
    another, of how many, and the most that it adds to a terminal; None
    where it doesn't say, a netlist without transistors."""
    for line in spice.splitlines():
        if line.startswith(ESTIMATED_SQUARES):
            found = _ESTIMATED_COUNT.fullmatch(line.removeprefix(ESTIMATED_SQUARES))
            if found is None:
                raise ValueError(f"not a count of estimated squares: {line}")
            estimated, total, ohms = found.groups()
            return EstimatedSquares(int(estimated), int(total), float(ohms))
    return None
