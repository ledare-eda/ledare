"""What sign-off's check of a source's distance to its taps drew again of
the rows in its Python (signoff/source_taps/source_taps.py, deleted with
step 15j: the program's cells draw them again, signoff/cells/sources.rs), as
the rows draw them, from what a cell records: a transistor row from its
plan, turned and moved to where it stands (`row`); a tap row that
`mos.tap_row` drew, moved to where it stands (`moved`); a guard ring's
columns between its net's tap rows (`columns`); and the least gap at which
the rows stack two rows (`least_gap`).

Each is a call of the rows' crate through ledare.layout.rows._placement,
with the placement's copy of the PDK's rules (`native.rules`) and the rows'
figures that the layout keeps at the least (`Tech.least_rows`): it reads a
plan and a drawn row by their attributes and gives back a drawn row's
fields, of which mos.py makes its `Row`, a moved row's rectangles, which
this puts in a copy of the row with each shape's layer and net, each
terminal's other fields and the row's other fields kept, as
`dataclasses.replace` does, or shapes.
"""

from __future__ import annotations

from collections.abc import Collection, Sequence
from dataclasses import replace

from ledare.layout.cell import Shape
from ledare.layout.devices import mos
from ledare.layout.geometry import Rect
from ledare.layout.rows import _placement
from ledare.layout.rows.native import MosRow, rules
from ledare.layout.tech import Tech


def row(
    tech: Tech, plan: MosRow, single: Collection[str], corner: tuple[int, int]
) -> mos.Row:
    """The transistor row of `plan`, which a cell records, as the rows
    draw it, its heads on the nets of `single` one cut, turned over where
    its sources and drains face down (`MosRow.up`), and moved so that its
    diffusion's lower left corner stands at `corner` (rows/building.rs's
    `redrawn`)."""
    found = rules(tech).redrawn(tech.least_rows, plan, list(single), corner)
    return mos._row(found, [*plan.groups, *plan.images])


def moved(row: mos.Row, dx: int, dy: int) -> mos.Row:
    """`row` moved by (dx, dy), its coordinates moved and every other field
    kept, a tap's rows of contacts among them (rows/building.rs's
    `shifted`)."""
    return _replaced(row, _placement.shifted(row, dx, dy))


# What the crate moved or turned of a row: its shapes' rectangles, in their
# order, its terminals' straps, its bottom, top, diffusion, rail, end and
# butted taps.
_Moved = tuple[
    list[tuple[int, int, int, int]],
    list[tuple[int, int, int, int]],
    int,
    int,
    tuple[int, int, int, int],
    tuple[int, int, int, int] | None,
    int,
    list[tuple[int, int, int, int]],
]


def _replaced(row: mos.Row, found: _Moved) -> mos.Row:
    """`row` with what the crate moved or turned of it, `found`, each
    shape's layer and net and each terminal's other fields kept, and its
    other fields."""
    rects, straps, bottom, top, active, rail, end, butts = found
    return replace(
        row,
        shapes=[
            Shape(s.layer, Rect(*r), s.net)
            for s, r in zip(row.shapes, rects, strict=True)
        ],
        terminals=[
            replace(t, strap=Rect(*r))
            for t, r in zip(row.terminals, straps, strict=True)
        ],
        bottom=bottom,
        top=top,
        active=Rect(*active),
        rail=None if rail is None else Rect(*rail),
        end=end,
        butts=[Rect(*butt) for butt in butts],
    )


def columns(
    tech: Tech,
    across: tuple[int, int],
    kind: str,
    net: str,
    contact_rows: int,
    rail_width: int,
    tap_width: int,
    taps: Sequence[mos.Row],
) -> list[Shape]:
    """The shapes of both columns of a guard ring of `kind` on `net` whose
    left column's tap stands from `across[0]` and the right one's from
    `across[1]`, as a cell records the ring, of its tap rows' `contact_rows`
    and `rail_width` (0 for the least), at least `tap_width` wide, between
    the ring's net's tap rows `taps`, placed, bottom up, the first its
    bottom and the last its top, as the rows draw a ring's columns
    (rows/rings.rs's `recorded`)."""
    return [
        Shape(layer, Rect(x0, y0, x1, y1), shape_net)
        for layer, x0, y0, x1, y1, shape_net in rules(tech).ring_columns(
            tech.least_rows,
            across,
            kind,
            net,
            contact_rows,
            rail_width,
            tap_width,
            taps,
        )
    ]


def least_gap(tech: Tech, a: mos.Row, b: mos.Row) -> int:
    """The least gap from row `a`'s `top` to the `bottom` of row `b` above
    it, rows of transistors or taps, with no gap asked for, as the rows'
    stacking places them: the rules between their shapes, the space between
    shapes of one layer and the rules between layers; between diffusion of
    different implants or wells; and a tap's array of contacts
    (rows/stacking.rs's `least_gap`)."""
    return rules(tech).least_gap(tech.least_rows, a, b)
