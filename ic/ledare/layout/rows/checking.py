"""The rows' own rules (`native_problems`), which native rows
(`native.place`, for `Layout.place_rows` and `Layout.place_frames`) must
keep to be placed at all, before anything is routed. Each broken rule is
a `Problem` that names the row by its number among the rows of
transistors and taps ("rows[k]"), says what is wrong and what would be
valid.

The rules: at least one row of transistors, each naming at least one,
and a mirrored row as many on each side, turned up or down, its dummies a
whole number from 0; every name a core MOSFET of the schematic, a row's
all NMOS or all PMOS; each device's fingers split evenly between its
places, mirrored devices of one size and as many fingers per place, each
mirrored to one device; each tap row the bulk of NMOS or of PMOS
transistors, and a well's taps in a well with a PMOS row; a row's
transistors on one bulk net, a well's rows on one (with its taps), and
the rows outside wells on one, the substrate's; a tap row of each
transistor row's bulk that reaches it, outside wells for NMOS and in its
well for PMOS; and a butted row (`Transistors.butted`) next to no row of
its implant, of transistors or taps, nor to another butted row, so that
its implant is a run of its own, which the butted taps' implant can meet
at its butting edges and beside them, where the neighbours' implant is
whole (`stacking`).

Native placement's passive rows, of resistors or of a capacitor, which
aren't among the rows here, are outside wells, as NMOS rows are, and so
end a well's run where they stand (`native_problems`'s `breaks`).

The taps and bulks are checked only once every row names devices, a
mirrored row as many on each side, all core MOSFETs of the schematic, a
row's of one polarity. Then the tap rows' nets are checked first; once
they are right, the well taps' wells and each row's bulk net; once those
are, the bodies' nets; once those agree, the taps' reach.

The checks are the rows' crate's (rows/checking.rs), which this calls.
"""

from __future__ import annotations

from collections.abc import Collection, Mapping, Sequence

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.rows.declarations import CellRow, Problem, crate


def native_problems(
    rows: Sequence[CellRow],
    devices: Mapping[str, circuit_pb2.Mosfet],
    breaks: Collection[int] = (),
) -> list[Problem]:
    """Device, orientation, finger, symmetry and body checks before routing,
    by the rows' crate (rows/checking.rs).

    ``breaks`` are the rows (by index) above which a row of no transistors
    or taps stands, between them and the row before: native placement's
    passive rows, of resistors or of a capacitor, which are outside wells,
    as an NMOS row is, and so end a run of rows in a well, as they are
    drawn (`stacking`): a well's
    taps reach only the rows in their well, and a substrate tap the NMOS
    rows across them."""
    found = crate.native_problems(rows, devices, set(breaks))
    return [Problem(path, wrong, valid) for path, wrong, valid in found]
