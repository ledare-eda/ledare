"""The rows' shapes: each transistor row drawn by `mos` in its own
coordinates, centred on x = 0 with its sources and drains up
(`build_mos`), and each tap row 1 um wide from x = 0 (`upright`, both);
then turned over for sources and drains down (`turned`, and `facing` for
every row as its declaration turns it) and moved into place (`shifted`).

A row that isn't mirrored is centred on the middle of its diffusion,
rounded down to the grid. A symmetric row is drawn half by half, each from
its own transistors and ending at x = 0, the axis, and the right half is
mirrored (x to -x): the halves' shapes are mirror images, with each half's
own nets, where they share diffusion alike, which they may not where nets
have no image. Where the halves' diffusion doesn't meet at the axis, their
straps nearest it keep `axis_clearance` from it, so that mirror images'
tracks above them can share a height. A row's dummies (`MosRow.dummies`) stand at its
outer ends: both ends of a row that isn't mirrored, and each half's end
away from the axis, so that the halves are still mirror images.

A row's terminals (`mos.Terminal`) are where its straps end at its edges,
on the side of its sources and drains ("sd") or of its gates; turned and
moved with the row, they are where routing goes on from. The tap checks
and stacking need only a tap row's height, which doesn't depend on its
width, so tap rows are drawn across the rows only once those are placed
(see `native.place`).

The rows are built in Rust, by the rows' crate (rows/building.rs), which
this calls through ic.ledare.layout.rows._placement with its own copy of
the PDK's rules (`rules`) and the rows' figures that the layout keeps at
the least (`Tech.least_rows`), proposals/done/rows_in_rust.md, step 11: it reads
the planned rows and the drawn rows by their attributes, and gives back a
built row's fields, of which mos.py makes its `Row`, or, of a row moved or
turned, its rectangles, which this puts in a copy of the row with each
shape's layer and net, each terminal's other fields and the row's other
fields kept, as `dataclasses.replace` does.
"""

from __future__ import annotations

import weakref
from collections.abc import Collection, Sequence
from dataclasses import replace

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.devices import mos
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import _placement
from ic.ledare.layout.rows.placed import RowsError
from ic.ledare.layout.rows.planning import MosRow, Row
from ic.ledare.layout.tech import Tech, TechError

# The placement's own copy of each PDK's rules in Rust, by the rules in Rust
# of `Tech` (`Tech._core`), which its copies share (`Tech.with_least_rows`),
# kept as long as those: no Rust value crosses between the extensions.
_RULES: weakref.WeakKeyDictionary[object, _placement.Rules] = (
    weakref.WeakKeyDictionary()
)


def rules(tech: Tech) -> _placement.Rules:
    """`tech`'s rules in Rust, as the placement's stages read them, with
    the errors that they raise: `TechError`, `mos.MosError` and
    `RowsError`."""
    found = _RULES.get(tech._core)
    if found is None:
        found = _placement.Rules(
            tech.pdk.descriptor.SerializeToString(),
            TechError,
            mos.MosError,
            RowsError,
        )
        _RULES[tech._core] = found
    return found


def axis_clearance(tech: Tech, matched: bool = False) -> int:
    """How far from the axis the straps of a mirrored row's halves keep,
    where their diffusion doesn't meet at it: far enough for "m2" tracks
    that reach half a via pad past mirror images' straps, x and -x, towards
    the axis to keep the space of "m2" across it, on the grid. A `matched`
    strap's first via1 has its "m2" pad enclose it by the PDK's figure for a
    matched device's cuts (`Tech.matched_enclosure`), as the lowering draws
    it, which reaches further where the figure is the larger."""
    return rules(tech).axis_clearance(tech.least_rows, matched)


def _widths(row: MosRow) -> tuple[list[int], list[int]]:
    """The widths of `row`'s groups and of its images, each in the order in
    which a set of them iterates, which says the first too narrow for its
    contacts (`mos.mos_row`)."""
    return list({g.width for g in row.groups}), list({g.width for g in row.images})


def upright(
    tech: Tech, rows: Sequence[Row], single: Collection[str] = ()
) -> list[mos.Row]:
    """Each of `rows` drawn in its own coordinates: transistor rows
    centred on x = 0 with their sources and drains up (`build_mos`), their
    heads on the nets of `single` one cut, and tap rows 1 um wide from
    x = 0."""
    found = rules(tech).upright(
        tech.least_rows,
        rows,
        list(single),
        [_widths(row) for row in rows if isinstance(row, MosRow)],
    )
    return [
        mos._row(fields, [*row.groups, *row.images])
        if isinstance(row, MosRow)
        else mos._row(fields)
        for row, fields in zip(rows, found, strict=True)
    ]


def build_mos(tech: Tech, row: MosRow, single: Collection[str] = ()) -> mos.Row:
    """A transistor row, centred on x = 0, sources and drains up, its heads
    on the nets of `single` one cut (`mos.mos_row`)."""
    found = rules(tech).build_mos(tech.least_rows, row, list(single), _widths(row))
    return mos._row(found, [*row.groups, *row.images])


def _moved(
    row: mos.Row,
    found: tuple[
        list[tuple[int, int, int, int]],
        list[tuple[int, int, int, int]],
        int,
        int,
        tuple[int, int, int, int],
        tuple[int, int, int, int] | None,
        int,
        list[tuple[int, int, int, int]],
    ],
) -> mos.Row:
    """`row` with what the Rust moved or turned of it, its shapes'
    rectangles, in their order, its terminals' straps and its other
    coordinates, each shape's layer and net and each terminal's other
    fields kept, and its other fields."""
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


def shifted(row: mos.Row, dx: int, dy: int = 0) -> mos.Row:
    """`row` moved by (dx, dy), its coordinates moved and every other field
    kept, a tap's rows of contacts among them."""
    return _moved(row, _placement.shifted(row, dx, dy))


def turned(row: mos.Row) -> mos.Row:
    """`row` turned over (y to -y): sources and drains down, every other
    field kept, a tap's rows of contacts among them."""
    return _moved(row, _placement.turned(row))


def facing(rows: Sequence[Row], drawn: Sequence[mos.Row]) -> list[mos.Row]:
    """`rows` as `drawn` upright, each transistor row whose sources and
    drains face down turned over (`turned`)."""
    return [
        r if found is None else _moved(r, found)
        for r, found in zip(drawn, _placement.facing(rows, drawn), strict=True)
    ]


def gathered(dummies: Sequence[circuit_pb2.Mosfet]) -> tuple[circuit_pb2.Mosfet, ...]:
    """`dummies`, those on one set of nets and of one size as one MOSFET
    with their fingers added up, in the order of their nets and sizes."""
    found: list[circuit_pb2.Mosfet] = []
    for first, fingers in _placement.gathered(
        [
            (
                (
                    m.d,
                    m.g,
                    m.s,
                    m.b,
                    m.cell,
                    m.device_class,
                    m.polarity,
                    m.finger_width_nm,
                    m.length_nm,
                ),
                m.fingers,
            )
            for m in dummies
        ]
    ):
        mosfet = circuit_pb2.Mosfet()
        mosfet.CopyFrom(dummies[first])
        mosfet.fingers = fingers
        found.append(mosfet)
    return tuple(found)
