"""Guard rings (`declarations.ring`): the columns of taps that join a
ring's two tap rows at their ends, so that its tap is closed around the
rows between them.

Native placement (`native.place`) asks `Columns.of` where a ring's columns
stand across, before it stacks the rows: as near to the rows that the
ring surrounds as the rules between their shapes, implants and gate
contacts and the columns' let them, the ring's tap rows stopping at the
columns, flush (`native._ringed`). Once the rows are stacked,
`Columns.drawn` draws them from the ring's bottom tap to its top, their
contacts in each span between the ring's net's tap rows, as many as fit,
and their conductors running on into the tap rows' at the corners and
out to the columns' outer edges. A column is a tap row turned upright
(`mos.tap_column`), of the ring's tap rows' contact rows and rail width.
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.devices import mos, primitives
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows.planning import in_well
from ic.ledare.layout.rows.stacking import implant_of, poly_contacts, space_between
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
        stand."""
        template = _template(tech, kind, net, contact_rows, rail_width, tap_width)
        (tap,) = [s.rect for s in template if s.layer == "tap"]
        low = min(s.rect.x0 for s in template)
        high = max(s.rect.x1 for s in template)
        left = min(r.extent.x0 for r in inner)
        right = max(r.extent.x1 for r in inner)
        # The right column, its innermost shape the gap beyond `right`; the
        # left one by the mirror images of the rows and of the column, about
        # x = 0, as `_gap` reads a column right of a row.
        mirrored = [Shape(s.layer, _flip(s.rect), s.net) for s in template]
        on_right = max(_gap(tech, r, template, tap, low, right, kind) for r in inner)
        on_left = max(
            _gap(tech, _mirrored(r), mirrored, _flip(tap), -high, -left, kind)
            for r in inner
        )
        at_left = tech.snap_down(left - on_left - high)
        at_right = tech.snap_up(right + on_right - low)
        return Columns(
            left=at_left,
            right=at_right,
            width=tap.width,
            outer_left=at_left + low,
            outer_right=at_right + high,
            inner=(left, right),
            kind=kind,
            net=net,
            contact_rows=contact_rows,
            rail_width=rail_width,
            tap_width=tap_width,
        )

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
        template = _template(tech, kind, net, contact_rows, rail_width, tap_width)
        (tap,) = [s.rect for s in template if s.layer == "tap"]
        return Columns(
            left=left,
            right=right,
            width=tap.width,
            outer_left=left + min(s.rect.x0 for s in template),
            outer_right=right + max(s.rect.x1 for s in template),
            inner=(left + tap.width, right),
            kind=kind,
            net=net,
            contact_rows=contact_rows,
            rail_width=rail_width,
            tap_width=tap_width,
        )

    def meeting(self, tech: Tech) -> tuple[int, int]:
        """Where the columns' implant meets the other, the rows', on the
        left and on the right: halfway between the rows' edges and the
        columns' taps, as stacking meets two rows' implants
        (`stacking._boundary`)."""
        return (
            tech.snap_up((self.inner[0] + self.left + self.width) // 2),
            tech.snap_down((self.inner[1] + self.right) // 2),
        )

    def drawn(self, tech: Tech, taps: Sequence[mos.Row]) -> list[Shape]:
        """Both columns' shapes, between the ring's net's tap rows `taps`,
        placed, bottom up, the first its bottom and the last its top: in
        each span between two of them, as many contacts as fit from a
        contact's space above the lower row's contacts to a contact's space
        below the upper row's, the array's both ways and there where the
        column's rows are as many as an array counts (`contact_span`), as
        the guard rings' check counts them; of the strap cuts above them,
        those that keep their layer's space from the tap rows' own; and
        their conductors out to the columns' outer edges (`_outward`)."""
        bottom, top = taps[0], taps[-1]
        ends = tech.enclosure("tap", "contact").ends
        spans = []
        for lower, upper in zip(taps, taps[1:]):
            lo, hi = contact_span(
                tech,
                [s.rect for s in lower.shapes if s.layer == "contact"],
                [s.rect for s in upper.shapes if s.layer == "contact"],
                self.contact_rows,
            )
            spans.append((lo - ends, hi + ends))
        reach: dict[str, tuple[int, int]] = {"tap": (bottom.active.y0, top.active.y1)}
        for layer in {s.layer for s in bottom.shapes} & {s.layer for s in top.shapes}:
            if layer != "tap" and not tech.is_cut(layer):
                reach[layer] = (
                    min(s.rect.y0 for s in bottom.shapes if s.layer == layer),
                    max(s.rect.y1 for s in top.shapes if s.layer == layer),
                )
        theirs = [s for row in taps for s in row.shapes if tech.is_cut(s.layer)]
        return [
            self._outward(tech, shape, x0 == self.left)
            for x0 in (self.left, self.right)
            for shape in mos.tap_column(
                tech,
                self.kind,
                self.net,
                x0,
                reach,
                spans,
                self.rail_width,
                self.contact_rows,
                self.tap_width,
            )
            if shape.layer == "contact"
            or not tech.is_cut(shape.layer)
            or all(
                shape.rect.squared_distance(c.rect)
                >= tech.cut(shape.layer).space_nm ** 2
                for c in theirs
                if c.layer == shape.layer
            )
        ]

    def _outward(self, tech: Tech, shape: Shape, left: bool) -> Shape:
        """A column's `shape`, the `left` one's or the right one's, a
        conductor run on to the column's outer edge where it stops short of
        it, as a wide tap's rail is narrower than its tap, so that it meets
        the ring's tap rows' rails, which run on to it (`native._closing`),
        flush, and the ring's metal has no step at its corners."""
        if shape.layer not in tech.conductors or tech.is_cut(shape.layer):
            return shape
        r = shape.rect
        if left:
            return Shape(
                shape.layer,
                Rect(min(r.x0, self.outer_left), r.y0, r.x1, r.y1),
                shape.net,
            )
        return Shape(
            shape.layer, Rect(r.x0, r.y0, max(r.x1, self.outer_right), r.y1), shape.net
        )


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
    space = primitives.ring_gap(tech, contact_rows)
    return (
        max(r.y1 for r in lower) + space,
        min(r.y0 for r in upper) - space,
    )


def _template(
    tech: Tech,
    kind: str,
    net: str,
    contact_rows: int,
    rail_width: int,
    tap_width: int,
) -> list[Shape]:
    """A column of a ring of `kind` on `net` from x = 0, of one span, whose
    shapes across give where its columns' shapes stand."""
    return mos.tap_column(
        tech,
        kind,
        net,
        0,
        _whole(tech),
        [(0, 4 * _least(tech))],
        rail_width,
        contact_rows,
        tap_width,
    )


def _active(kind: str) -> str:
    """The diffusion layer of a row of `kind`, a tap's or a transistor's."""
    return "tap" if kind in ("ptap", "ntap") else "diff"


def _least(tech: Tech) -> int:
    return tech.cut("contact").size_nm + 2 * tech.enclosure("tap", "contact").ends


def _whole(tech: Tech) -> dict[str, tuple[int, int]]:
    """Every layer from y = 0 to a column's template's height."""
    top = 4 * _least(tech)
    return {layer: (0, top) for layer in ("tap", *tech.conductors)}


def _flip(r: Rect) -> Rect:
    """`r` mirrored about x = 0."""
    return Rect(-r.x1, r.y0, -r.x0, r.y1)


def _mirrored(row: mos.Row) -> mos.Row:
    """`row` mirrored about x = 0: its shapes, diffusion and butted taps."""
    return mos.Row(
        shapes=[Shape(s.layer, _flip(s.rect), s.net) for s in row.shapes],
        terminals=[],
        bottom=row.bottom,
        top=row.top,
        active=_flip(row.active),
        kind=row.kind,
        butts=[_flip(b) for b in row.butts],
    )


def _gap(
    tech: Tech,
    row: mos.Row,
    column: Sequence[Shape],
    tap: Rect,
    low: int,
    right: int,
    kind: str,
) -> int:
    """The least gap from `right`, the rows' right edge, to the innermost
    shape of a column of `kind`, `column` drawn with its innermost at `low`
    and its tap at `tap`, right of `row`: the rules between their shapes;
    the row's implant and the column's, where they differ, which meet
    halfway between `right` and the column's tap; and, where one is in an
    n-well and the other isn't, as a ring around a ring stands, the well's
    enclosure of the one and its space from the other."""
    need = 0
    rightmost: dict[str, int] = {}
    for s in row.shapes:
        rightmost[s.layer] = max(rightmost.get(s.layer, s.rect.x1), s.rect.x1)
    leftmost: dict[str, int] = {}
    for s in column:
        leftmost[s.layer] = min(leftmost.get(s.layer, s.rect.x0), s.rect.x0)
    for la, edge in rightmost.items():
        for lb, start in leftmost.items():
            space = space_between(tech, la, lb)
            if space:
                need = max(need, space - (start - low) - (right - edge))
    implant = implant_of(row.kind)
    column_implant = implant_of(kind)
    tap_at = tap.x0 - low
    if in_well(row.kind) != in_well(kind):
        inside, outside = (
            (_active(row.kind), "tap")
            if in_well(row.kind)
            else ("tap", _active(row.kind))
        )
        well = tech.enclosure("nwell", inside).sides + tech.space("nwell", outside)
        need = max(need, well - tap_at - (right - row.active.x1))
    if implant == column_implant:
        return need
    reach = tech.enclosure(column_implant, "tap").sides
    # The implants meet halfway between `right` and the column's tap
    # (`Columns.meeting`), so that the distance between them is twice what
    # each must reach: the column's implant past its tap, the row's past its
    # diffusion, and, where the PDK keeps p+ off gate contacts (SKY130's
    # licon.9), the column's p+ from the row's gate contacts.
    enclosure = tech.enclosure(implant, "diff").sides
    need = max(need, 2 * max(reach, enclosure + row.active.x1 - right) - tap_at)
    clearance = tech.rules.mos.poly_contact_to_pplus_nm
    if clearance and column_implant == "pplus":
        for contact in poly_contacts(row):
            need = max(need, 2 * (contact.x1 + clearance - right) - tap_at)
    return need
