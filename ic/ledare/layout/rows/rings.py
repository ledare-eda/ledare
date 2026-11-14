"""Guard rings (`declarations.ring`): the columns of taps that join a
ring's two tap rows at their ends, so that its tap is closed around the
rows between them.

Native placement (`native.place`) asks `Columns.of` where a ring's columns
stand across, before it stacks the rows: as near to the rows that the
ring surrounds as the rules between their shapes, implants and gate
contacts and the columns' let them, the ring's tap rows stopping at the
columns, flush (rows/native.rs's `ringed`). Once the rows are stacked,
`Columns.drawn` draws them from the ring's bottom tap to its top, their
contacts in each span between the ring's net's tap rows, as many as fit,
and their conductors running on into the tap rows' at the corners and
out to the columns' outer edges. A column is a tap row turned upright
(`mos.tap_column`), of the ring's tap rows' contact rows and rail width.

The columns are the rows' crate's (rows/rings.rs), which this calls through
ic.ledare.layout.rows._placement with the placement's copy of the PDK's
rules (`building.rules`), proposals/done/rows_in_rust.md, step 11: it reads the
rows and the columns by their attributes and gives back the columns'
fields and shapes.
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.devices import mos
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows.building import rules
from ic.ledare.layout.tech import Tech


@dataclass(frozen=True)
class Columns:
    """Where a ring's columns stand across: the left column's tap from
    `left` and the right one's from `right`, each `width` wide, their
    shapes from `outer_left` to `outer_right`, the rows that it surrounds
    from `inner`'s left to its right; on the ring's net, of a tap row's
    `kind`, with `contact_rows` and `rail_width` (0 for the least), its tap
    rows', and at least `tap_width` wide, its tap rows' least height
    (`native.tap_width`)."""

    left: int
    right: int
    width: int
    outer_left: int
    outer_right: int
    inner: tuple[int, int]
    kind: str
    net: str
    contact_rows: int
    rail_width: int
    tap_width: int = 0

    @staticmethod
    def of(
        tech: Tech,
        inner: Sequence[mos.Row],
        kind: str,
        net: str,
        contact_rows: int,
        rail_width: int,
        tap_width: int = 0,
    ) -> Columns:
        """The columns of a ring of `kind` on `net` around the rows of
        transistors `inner`, or, around a ring, that ring's rows and its tap
        rows, which span its columns, as near to them as the rules let them
        stand: the rules between their shapes; the rows' implant and the
        columns', where they differ, which meet halfway between the rows'
        edge and the column's tap, the columns' p+ the PDK's clearance from
        the rows' gate contacts where it has one; and, where one is in an
        n-well and the other isn't, as a ring around a ring stands, the
        well's enclosure of the one and its space from the other."""
        found = rules(tech).columns_of(
            tech.least_rows, inner, kind, net, contact_rows, rail_width, tap_width
        )
        return Columns(*found)

    @staticmethod
    def standing(
        tech: Tech,
        left: int,
        right: int,
        kind: str,
        net: str,
        contact_rows: int,
        rail_width: int,
        tap_width: int = 0,
    ) -> Columns:
        """The columns of a ring of `kind` on `net` whose left column's tap
        stands from `left` and the right one's from `right`, of
        `contact_rows`, `rail_width` and `tap_width` as `of` takes them, as
        a cell's record of a ring gives them; the rows that it surrounds
        taken to reach the columns' taps, which `drawn` doesn't read."""
        found = rules(tech).columns_standing(
            tech.least_rows,
            left,
            right,
            kind,
            net,
            contact_rows,
            rail_width,
            tap_width,
        )
        return Columns(*found)

    def meeting(self, tech: Tech) -> tuple[int, int]:
        """Where the columns' implant meets the other, the rows', on the
        left and on the right: halfway between the rows' edges and the
        columns' taps, as stacking meets two rows' implants."""
        return rules(tech).meeting(self)

    def drawn(self, tech: Tech, taps: Sequence[mos.Row]) -> list[Shape]:
        """Both columns' shapes, between the ring's net's tap rows `taps`,
        placed, bottom up, the first its bottom and the last its top: in
        each span between two of them, as many contacts as fit from a
        contact's space above the lower row's contacts to a contact's space
        below the upper row's, the array's both ways and there where the
        column's rows are as many as an array counts (`contact_span`), as
        the guard rings' check counts them; of the strap cuts above them,
        those that keep their layer's space from the tap rows' own; and
        their conductors out to the columns' outer edges, so that they meet
        the ring's tap rows' rails, which run on to them
        (rows/native.rs's `closing`), flush, and the ring's metal has no step at its
        corners."""
        return [
            Shape(layer, Rect(x0, y0, x1, y1), net)
            for layer, x0, y0, x1, y1, net in rules(tech).columns_drawn(
                tech.least_rows, self, taps
            )
        ]


def contact_span(
    tech: Tech, lower: Sequence[Rect], upper: Sequence[Rect], contact_rows: int
) -> tuple[int, int]:
    """Where a guard ring's column of `contact_rows` rows of contacts may
    stand its contacts between two of its tap rows, whose contacts are
    `lower` and `upper`, along it: from a contact's space above the lower's
    to a contact's space below the upper's, the array's where the column
    keeps it (`primitives.ring_space`), as there its contacts and the tap
    rows' may form one array, or past the contacts' reach where the PDK's
    decks read them as one array (`primitives.ring_gap`)."""
    return rules(tech).contact_span(lower, upper, contact_rows)
