"""The rows' places one above the other (`native_offsets`), and the
implants and wells over them once placed (`implants_and_wells`).

`native_offsets` gives each row, bottom up, the y it is moved by from its
own coordinates (turned as placed), on the grid, the bottom row's 0. The
gap between two rows is from the lower row's `top` to the upper's
`bottom` (a row's extent, which routing starts beyond), and a row is as
close above the one below as all of these allow:

* the gap asked for below it: native placement's stated gap
  (`Layout.place_rows`);
* the rules between their shapes: the space of a layer, and the rules
  between two layers, from the highest edge of each layer's shapes in the
  row below to the lowest edge of each in the row above, wherever they are
  across (the space between rows doesn't depend on their shapes' x);
* the implants and wells, which aren't among the rows' shapes: from a
  row's diffusion (`mos.Row.active`), its implant reaches as far as it
  encloses the diffusion and, for transistors, as far along the gates'
  poly as the other implant must keep off it, and its well as far as it
  encloses the diffusion; two rows of different implants, or one in a
  well and one not, keep their diffusion far enough apart for both;
  where p+ implant keeps off poly contacts, every row's heads also keep
  that clearance from its neighbours' enclosed p-diffusion or p-taps;
* a new well keeps the space of wells from the last one below, as if they
  were on different nets;
* a tap of more than one row of contacts (`tap(..., contact_rows=n)`), on
  a PDK whose contacts keep a larger space in an array, keeps its
  neighbours' contacts the array's pitch from its own where it is long
  enough for an array (rows/stacking.rs's `tap_array_gap`).

A passive row (a `passives.Drawing`, a resistor row or a capacitor row
of native placement) draws its own implants and markers, if any, and
stacks among the rows by the rules between its shapes and theirs,
implants and wells included, on every layer that has a rule, as above,
and by its drawing's own clearance (`passives.Drawing.clearance`): the
largest space that a resistor row's markers ask, or a capacitor's bottom
plate's from other metal of its layer. Every other row's shapes, its
implant and its well among them, keep that from the drawing's bounding
box. Two passive rows keep
the larger of their clearances between their bounding boxes. It ends the
runs of rows of one implant and of rows in a well, as a row of another
implant does, so that the rows' implants and wells reach past their
diffusion only by their own enclosures there.

A row's kind (`mos.Row.kind`) says what it needs: NMOS rows and well taps
are on n+ implant ("nplus") and the others on p+ ("pplus"), taps'
diffusion is "tap" and transistors' "diff", and PMOS rows and well taps
are in an n-well (`planning.in_well`). `implants_and_wells` draws each
run of rows of one implant under one implant shape, meeting the runs below
and above halfway, and each run of rows in a well in one n-well, both
across all the rows' diffusion and past it by their enclosure. Where the
PDK keeps p+ implant off poly contacts, that implant is split into bands
that keep clear of every row's gate contacts, dropping bands without
diffusion. The bands span the rows, so no notch is cut into the implant.

The stacking is the rows' crate's (rows/stacking.rs), which this calls
through ic.ledare.layout.rows._placement with the placement's copy of the
PDK's rules (`building.rules`), proposals/done/rows_in_rust.md, step 11: it
reads the rows, the drawings and the rings' values by their attributes,
and gives back offsets, lengths and shapes, each implant's or well's
edges by the row that sets them, which this gives as the very row that it
was given (`Edge`).
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.devices import mos, passives
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import _placement
from ic.ledare.layout.rows.building import rules
from ic.ledare.layout.tech import Tech

# A row as stacking sees it: a row of transistors or taps, or a passive
# row's drawing.
Stacked = mos.Row | passives.Drawing


def native_offsets(
    tech: Tech, built: Sequence[Stacked], gaps: Sequence[int]
) -> list[int]:
    """Place native rows bottom up, with minimum gaps between their envelopes.

    Gaps are in nm, one per adjacent pair, before the PDK clearances are
    imposed. No routing choices enter this calculation.
    """
    return rules(tech).native_offsets(tech.least_rows, built, list(gaps))


def least_apart(tech: Tech, built: Sequence[Stacked]) -> list[int]:
    """How far above each row of `built`, bottom up, the next one's offset
    stands at least, as `native_offsets` places them with no gap asked for:
    the rules between their shapes and the wells' spaces, which no
    statement of a gap changes."""
    return rules(tech).least_apart(tech.least_rows, built)


def least_gap(tech: Tech, a: mos.Row, b: mos.Row) -> int:
    """The least gap from row `a`'s `top` to the `bottom` of row `b` above
    it, rows of transistors or taps, with no gap asked for: the rules
    between their shapes, the space between shapes of one layer and the
    rules between layers; between diffusion of different implants or wells;
    and a tap's array of contacts. The sign-off check of a source's
    distance to its taps reads it of the rows that it rebuilds as the rows
    build them (ic/ledare/signoff/source_taps/source_taps.py)."""
    return rules(tech).least_gap(tech.least_rows, a, b)


def space_between(tech: Tech, a: str, b: str) -> int:
    """The space at which rows' shapes on layers `a` and `b` are placed,
    their drawn space (`Tech.drawn_space`), or 0."""
    return rules(tech).space_between(tech.least_rows, a, b)


def implant_of(kind: str) -> str:
    """The implant of a row of `kind`: n+ for NMOS rows and well taps, else
    p+."""
    return _placement.implant_of(kind)


def implant_reach(tech: Tech, row: mos.Row) -> tuple[int, int]:
    """How far a row's implant reaches below and above its diffusion: as
    far as it must enclose the diffusion, and for transistors, as far along
    the gates' poly as the other implant must keep off it."""
    return rules(tech).implant_reach(row)


def poly_contacts(row: mos.Row) -> list[Rect]:
    """A row's contacts on poly: the gate heads, dummies too."""
    return [Rect(*r) for r in _placement.poly_contacts(row)]


@dataclass(frozen=True)
class Second:
    """A guard ring around a ring of the other region's taps, as
    `implants_and_wells` draws its wells: its `kind` ("ntap" or "ptap"),
    its columns' taps, left and right (`columns`), its bottom and top tap
    rows, of the rows placed, which set its wells' bottoms and tops
    (`taps`), and the bounds of the taps of the ring that it surrounds,
    its tap rows' and its columns' (`inner`)."""

    kind: str
    columns: tuple[Rect, Rect]
    taps: tuple[mos.Row, mos.Row]
    inner: Rect


@dataclass(frozen=True)
class RingColumns:
    """A guard ring's columns, as `implants_and_wells` draws their
    implant: their taps, left and right (`taps`), their implant (`layer`),
    where it meets the other implant on each side (`meeting`), and the
    ring's bottom and top tap rows, of the rows placed, which set the
    columns' bottom and top (`rows`)."""

    taps: tuple[Rect, Rect]
    layer: str
    meeting: tuple[int, int]
    rows: tuple[mos.Row, mos.Row]


def implants_and_wells(
    tech: Tech,
    placed: Sequence[Stacked],
    columns: Sequence[RingColumns] = (),
    seconds: Sequence[Second] = (),
) -> list[Shape]:
    """Implants over each run of rows of one implant, and wells over each
    run of rows in a well, from edge to edge of the rows of transistors and
    taps, a passive row ending a run: the implants first, then the wells.
    Each of a guard ring's `columns` (`RingColumns`) has its implant
    across it, enclosing its tap, where the other implant stops, a ring's
    before the ring's around it. Of a ring around a ring (`seconds`), a
    well's taps' ring is an annulus of n-well around the substrate's ring,
    each side at least the well's least width, grown outwards; and a
    substrate's taps' ring stands outside the well of the ring that it
    surrounds, which stops the well's enclosure past that ring's columns.
    Each shape's edges, by the rows that set them, are `edged`'s."""
    return [s for s, _ in edged(tech, placed, columns, seconds)]


@dataclass(frozen=True)
class Edge:
    """An implant's or a well's bottom or top as the rows move apart: the
    row of `placed`'s that sets it, and where it stands with that row as
    placed. An implant's edge that meets the other implant halfway between
    two rows stands at the farther row's reach, which bounds where the
    halfway edge stands whatever the gap between them; one that a row's
    gate contacts cut stands with that row, and one that a guard ring's
    columns cut with the ring's tap row that sets their bottom or top
    (decisions/authored_routing.md, "Frames side by side are placed in the
    one solve, ...")."""

    row: mos.Row
    y: int


# A shape with its bottom and top edges (`Edge`).
_Edged = tuple[Shape, tuple[Edge, Edge]]

# An edge's row as the Rust gives it: 0 for a row of those placed, 1 for a
# ring's columns' tap row and 2 for a ring around a ring's, each with its
# index and, of a ring's, 0 for the bottom; and where the edge stands.
_EdgeOut = tuple[tuple[int, int, int], int]


def _edged(
    found: Sequence[tuple[tuple[str, int, int, int, int, str], _EdgeOut, _EdgeOut]],
    placed: Sequence[Stacked],
    columns: Sequence[RingColumns] = (),
    seconds: Sequence[Second] = (),
) -> list[_Edged]:
    """The shapes that the Rust gave, each with its edges, each edge's row
    the one given."""

    def edge(found: _EdgeOut) -> Edge:
        (given, k, end), y = found
        if given == 1:
            return Edge(columns[k].rows[end], y)
        if given == 2:
            return Edge(seconds[k].taps[end], y)
        row = placed[k]
        assert isinstance(row, mos.Row)
        return Edge(row, y)

    return [
        (Shape(layer, Rect(x0, y0, x1, y1), net), (edge(low), edge(high)))
        for (layer, x0, y0, x1, y1, net), low, high in found
    ]


def edged(
    tech: Tech,
    placed: Sequence[Stacked],
    columns: Sequence[RingColumns] = (),
    seconds: Sequence[Second] = (),
) -> list[_Edged]:
    """`implants_and_wells`' shapes, each with its bottom and top edges by
    the rows that set them (`Edge`), those that a guard ring's columns cut
    or that its second ring draws by the ring's tap rows where they set
    them."""
    found = rules(tech).edged(placed, columns, seconds)
    return _edged(found, placed, columns, seconds)


def wells(tech: Tech, placed: Sequence[Stacked]) -> list[_Edged]:
    """`edged`'s wells where no ring stands around a ring, each with its
    bottom and top edges, drawn without the implants, which the tap
    distance doesn't read: one over each run of `placed`'s rows in a well,
    from edge to edge of the rows of transistors and taps, a passive row
    ending its run."""
    return _edged(rules(tech).wells(placed), placed)
