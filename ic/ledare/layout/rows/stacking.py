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
  enough for an array (`_tap_array_gap`).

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
"""

from __future__ import annotations

from collections.abc import Callable, Sequence
from dataclasses import dataclass
from itertools import pairwise

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.devices import mos, passives
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows.planning import in_well
from ic.ledare.layout.spacing import layer_space
from ic.ledare.layout.tech import Tech, TechError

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
    if len(gaps) != len(built) - 1:
        raise ValueError("one gap is required between each pair of native rows")
    offsets = [0]
    for i in range(1, len(built)):
        a, b = built[i - 1], built[i]
        gap = gaps[i - 1]
        if isinstance(a, mos.Row) and isinstance(b, mos.Row):
            gap = max(gap, least_gap(tech, a, b))
        else:
            gap = max(gap, _passive_gap(tech, a, b), _tap_array_gap(tech, a, b))
        offset = offsets[-1] + _top(a) + gap - _bottom(b)
        # A new well, apart from the last one below. (Wells on the same net
        # may be nearer on some PDKs; the layer's space is for any two.)
        wells = [j for j in range(i) if _in_well(built[j])]
        if isinstance(b, mos.Row) and _in_well(b) and not _in_well(a) and wells:
            c = built[wells[-1]]
            assert isinstance(c, mos.Row)
            top = offsets[wells[-1]] + c.active.y1 + _well_reach(tech, c)
            bottom = top + tech.space("nwell") + _well_reach(tech, b)
            offset = max(offset, bottom - b.active.y0)
        offsets.append(tech.snap_up(offset))
    return offsets


def least_apart(tech: Tech, built: Sequence[Stacked]) -> list[int]:
    """How far above each row of `built`, bottom up, the next one's offset
    stands at least, as `native_offsets` places them with no gap asked for:
    the rules between their shapes and the wells' spaces, which no
    statement of a gap changes."""
    offsets = native_offsets(tech, built, (0,) * (len(built) - 1))
    return [upper - lower for lower, upper in pairwise(offsets)]


def least_gap(tech: Tech, a: mos.Row, b: mos.Row) -> int:
    """The least gap from row `a`'s `top` to the `bottom` of row `b` above
    it, rows of transistors or taps, with no gap asked for: the rules
    between their shapes, the space between shapes of one layer and the
    rules between layers; between diffusion of different implants or wells;
    and a tap's array of contacts (`_tap_array_gap`). The sign-off check of
    a source's distance to its taps reads it of the rows that it rebuilds
    as the rows build them (ic/ledare/signoff/source_taps/source_taps.py)."""
    return max(
        _rules_gap(tech, a.shapes, a.top, b.shapes, b.bottom, space_between),
        _active_gap(tech, a, b) - (b.active.y0 - b.bottom) - (a.top - a.active.y1),
        _tap_array_gap(tech, a, b),
    )


def _top(row: Stacked) -> int:
    """Where a row's envelope ends at the top: a passive row's drawing's."""
    return row.top if isinstance(row, mos.Row) else row.bbox.y1


def _bottom(row: Stacked) -> int:
    return row.bottom if isinstance(row, mos.Row) else row.bbox.y0


def _in_well(row: Stacked) -> bool:
    """Whether a row is in an n-well; a passive row never is."""
    return isinstance(row, mos.Row) and in_well(row.kind)


def _rules_gap(
    tech: Tech,
    lower: Sequence[Shape],
    lower_top: int,
    upper: Sequence[Shape],
    upper_bottom: int,
    space_of: Callable[[Tech, str, str], int],
) -> int:
    """The least gap between rows whose envelopes end at ``lower_top`` and
    ``upper_bottom`` for the rules between their shapes, ``lower`` and
    ``upper``, by ``space_of`` between two layers: the space between shapes
    of one layer, more from wide metal, and the rules between layers."""
    gap = 0
    tops = _extremes(lower, max, lambda r: r.y1)
    bottoms = _extremes(upper, min, lambda r: r.y0)
    for la, top in tops.items():
        for lb, bottom in bottoms.items():
            space = space_of(tech, la, lb)
            if la == lb and space:
                # Wide metal, such as a rail of a stated width (place_rows's
                # rail_widths), keeps more from the layer's other shapes.
                space = max(
                    space, _wide_space(tech, lower, la), _wide_space(tech, upper, la)
                )
            if space:
                gap = max(gap, space - (bottom - upper_bottom) - (lower_top - top))
    return gap


def _tap_array_gap(tech: Tech, a: Stacked, b: Stacked) -> int:
    """The least gap between row `a` and row `b` above it where either is a
    tap of more than one row of contacts on which an array of contacts can
    form, on a PDK whose contacts keep a larger space in an array
    (`array_space_nm`): the other row's contacts at least the array's
    pitch, a contact and that space, from the tap's, so that none joins an
    array of them as the PDK's deck reads one; else 0.

    GF180MCU's deck takes contacts within 0.32 um of each other for one
    array, and holds every space in an array of 16 contacts or more, 1.5 um
    or more across both ways, to CO.2b's 0.28 um: a gate's head 0.255 um
    from a tap's two rows joined them, and the head's own 0.25 um spaces
    failed, as they did 0.32 um away, where 0.325 um passes. The pitch,
    0.50 um, is Ledare's conservative figure, the descriptor's own, as the
    descriptor has no field for the deck's 0.32 um. An array can form on a
    tap as long as the deck's least array, `array_cuts` - 1 contacts and as
    many array spaces (1.5 um), beside a row of transistors, whose contacts
    stand within the tap's length, as the tap spans the rows' diffusion;
    beside a passive row, whose contacts may stand beyond it, on any tap."""
    cut = tech.cut("contact")
    if not cut.array_space_nm:
        return 0
    least = (cut.array_cuts - 1) * (cut.size_nm + cut.array_space_nm)
    passive = any(isinstance(r, passives.Drawing) for r in (a, b))
    if not any(
        isinstance(r, mos.Row)
        and r.contact_rows > 1
        and (passive or r.active.width >= least)
        for r in (a, b)
    ):
        return 0
    below = [s.rect.y1 for s in a.shapes if s.layer == "contact"]
    above = [s.rect.y0 for s in b.shapes if s.layer == "contact"]
    if not below or not above:
        return 0
    pitch = cut.size_nm + cut.array_space_nm
    return pitch - (min(above) - _bottom(b)) - (_top(a) - max(below))


def _passive_gap(tech: Tech, a: Stacked, b: Stacked) -> int:
    """The least gap between row ``a`` and row ``b`` above it, one of them
    or both passive rows: the rules between their shapes, with a row of
    transistors' or taps' implant and well as far as they reach past its
    diffusion (`_reaching`), on every layer that has a rule; and the
    passive rows' clearances, which the other's shapes keep from their
    bounding boxes."""
    lower = _reaching(tech, a) if isinstance(a, mos.Row) else list(a.shapes)
    upper = _reaching(tech, b) if isinstance(b, mos.Row) else list(b.shapes)
    a_top, b_bottom = _top(a), _bottom(b)
    gap = _rules_gap(tech, lower, a_top, upper, b_bottom, layer_space)
    if isinstance(b, passives.Drawing):
        gap = max(gap, b.clearance - (a_top - max(s.rect.y1 for s in lower)))
    if isinstance(a, passives.Drawing):
        gap = max(gap, a.clearance - (min(s.rect.y0 for s in upper) - b_bottom))
    return gap


def _reaching(tech: Tech, row: mos.Row) -> list[Shape]:
    """A row's shapes, with its implant and, in a well, its well as far as
    they reach past its diffusion, as `implants_and_wells` draws them
    where a passive row ends their runs, across its butted taps too, whose
    implant meets it there."""
    active = row.extent
    below, above = implant_reach(tech, row)
    shapes = [
        *row.shapes,
        Shape(
            implant_of(row.kind),
            Rect(active.x0, active.y0 - below, active.x1, active.y1 + above),
        ),
    ]
    if in_well(row.kind):
        shapes.append(Shape("nwell", active.grown(_well_reach(tech, row))))
    return shapes


def _wide_space(tech: Tech, shapes: Sequence[Shape], layer: str) -> int:
    """The space that wide metal on `layer` among `shapes` keeps from the
    layer's other shapes, where there is any (`Tech.wide_space`); else 0."""
    if not tech.is_conductor(layer) or tech.is_cut(layer):
        return 0
    return max(
        (
            tech.wide_space(layer, min(s.rect.width, s.rect.height))
            for s in shapes
            if s.layer == layer
        ),
        default=0,
    )


def _extremes(
    shapes: Sequence[Shape],
    pick: Callable[[int, int], int],
    edge: Callable[[Rect], int],
) -> dict[str, int]:
    """The highest (or lowest) edge of each layer's shapes."""
    out: dict[str, int] = {}
    for shape in shapes:
        value = edge(shape.rect)
        out[shape.layer] = pick(out.get(shape.layer, value), value)
    return out


# Layers whose rules between rows `_active_gap` gives.
_IMPLANTS = ("nplus", "pplus", "nwell")


def space_between(tech: Tech, a: str, b: str) -> int:
    """The space at which rows' shapes on layers `a` and `b` are placed,
    their drawn space (`Tech.drawn_space`), or 0."""
    if a in _IMPLANTS or b in _IMPLANTS:
        return 0
    if a == b:
        if tech.is_cut(a):
            return tech.cut(a).space_nm
        return tech.drawn_space(a) if tech.layer(a).min_space_nm else 0
    # A rule between two layers is given once, either way round.
    for layer, other in ((a, b), (b, a)):
        try:
            return tech.drawn_space(layer, other)
        except TechError:
            pass
    return 0


def implant_of(kind: str) -> str:
    return "nplus" if kind in ("nmos", "ntap") else "pplus"


def _active_layer(kind: str) -> str:
    return "tap" if kind in ("ptap", "ntap") else "diff"


def implant_reach(tech: Tech, row: mos.Row) -> tuple[int, int]:
    """How far a row's implant reaches below and above its diffusion: as
    far as it must enclose the diffusion, and for transistors, as far along
    the gates' poly as the other implant must keep off it."""
    enclosure = tech.enclosure(implant_of(row.kind), _active_layer(row.kind)).sides
    rule = tech.rules.mos.implant_gate_poly_nm
    poly = [s.rect for s in row.shapes if s.layer == "poly"]
    if not rule or not poly:
        return enclosure, enclosure
    below = row.active.y0 - min(r.y0 for r in poly)
    above = max(r.y1 for r in poly) - row.active.y1
    # Poly that ends nearer the gate than the rule must be clear of the
    # other implant altogether, edges included.
    return (
        max(enclosure, min(below + tech.grid, rule)),
        max(enclosure, min(above + tech.grid, rule)),
    )


def _active_gap(tech: Tech, a: mos.Row, b: mos.Row) -> int:
    """The least distance between the diffusion of rows `a` (below) and `b`,
    for their implants and wells."""
    la, lb = _active_layer(a.kind), _active_layer(b.kind)
    need = 0
    if implant_of(a.kind) != implant_of(b.kind):
        need = max(need, implant_reach(tech, a)[1] + implant_reach(tech, b)[0])
    if in_well(a.kind) != in_well(b.kind):
        inside, outside = (la, lb) if in_well(a.kind) else (lb, la)
        need = max(
            need, tech.enclosure("nwell", inside).sides + tech.space("nwell", outside)
        )
    clearance = tech.rules.mos.poly_contact_to_pplus_nm
    if clearance:
        for row, other, above in ((a, b, True), (b, a, False)):
            if implant_of(other.kind) != "pplus":
                continue
            enclosure = tech.enclosure("pplus", _active_layer(other.kind)).sides
            for contact in poly_contacts(row):
                reach = (
                    contact.y1 - row.active.y1 if above else row.active.y0 - contact.y0
                )
                need = max(need, reach + clearance + enclosure)
    return need


def poly_contacts(row: mos.Row) -> list[Rect]:
    """A row's contacts on poly: the gate heads, dummies too."""
    poly = [s.rect for s in row.shapes if s.layer == "poly"]
    return [
        s.rect
        for s in row.shapes
        if s.layer == "contact" and any(p.overlaps(s.rect) for p in poly)
    ]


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
    across it, enclosing its tap, where the other implant stops
    (`_columned`), a ring's before the ring's around it. Of a ring around a
    ring (`seconds`), a well's taps' ring is an annulus of n-well around
    the substrate's ring, each side at least the well's least width, grown
    outwards; and a substrate's taps' ring stands outside the well of the
    ring that it surrounds, which stops the well's enclosure past that
    ring's columns (`_seconds`).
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
    rows = [r for r in placed if isinstance(r, mos.Row)]
    if not rows:
        return []
    left = min(r.extent.x0 for r in rows)
    right = max(r.extent.x1 for r in rows)
    implants = [
        p
        for segment in _segments(placed)
        for p in _implants(tech, segment, left, right)
    ]
    for ring in columns:
        implants = _columned(tech, implants, ring)
    return implants + _seconds(tech, wells(tech, placed), seconds)


def wells(tech: Tech, placed: Sequence[Stacked]) -> list[_Edged]:
    """`edged`'s wells where no ring stands around a ring, each with its
    bottom and top edges, drawn without the implants, which the tap
    distance doesn't read: one over each run of `placed`'s rows in a well,
    from edge to edge of the rows of transistors and taps, a passive row
    ending its run."""
    rows = [r for r in placed if isinstance(r, mos.Row)]
    if not rows:
        return []
    left = min(r.extent.x0 for r in rows)
    right = max(r.extent.x1 for r in rows)
    enclosure = max((_well_reach(tech, r) for r in rows if in_well(r.kind)), default=0)
    found: list[_Edged] = []
    for segment in _segments(placed):
        for bottom, top, low, high in _well_spans(tech, segment):
            well = Shape(
                "nwell", Rect(left - enclosure, bottom, right + enclosure, top)
            )
            found.append((well, (Edge(low, bottom), Edge(high, top))))
    return found


def _segments(placed: Sequence[Stacked]) -> list[list[mos.Row]]:
    """The runs of `placed`'s rows of transistors and taps between passive
    rows, bottom up."""
    segments: list[list[mos.Row]] = [[]]
    for r in placed:
        if isinstance(r, mos.Row):
            segments[-1].append(r)
        elif segments[-1]:
            segments.append([])
    return [s for s in segments if s]


def _seconds(
    tech: Tech, wells: Sequence[_Edged], seconds: Sequence[Second]
) -> list[_Edged]:
    """`wells` with the wells of the rings around rings, `seconds`
    (`implants_and_wells`), each with its edges (`Edge`)."""
    out = list(wells)
    enclosure = tech.enclosure("nwell", "tap").sides
    for second in seconds:
        if second.kind == "ntap":
            out += _annulus(tech, second)
            continue
        # The well inside stops its enclosure past the ring's columns, which
        # it surrounds, between them and this ring's, its bottom and top
        # where they were.
        bottom, top = (row.active for row in second.taps)
        lo = second.inner.x0 - enclosure
        hi = second.inner.x1 + enclosure
        out = [
            (
                Shape(
                    s.layer,
                    Rect(max(s.rect.x0, lo), s.rect.y0, min(s.rect.x1, hi), s.rect.y1),
                    s.net,
                ),
                edges,
            )
            if bottom.y1 <= s.rect.y0 and s.rect.y1 <= top.y0
            else (s, edges)
            for s, edges in out
        ]
    return out


def _annulus(tech: Tech, second: Second) -> list[_Edged]:
    """The n-well of a well's taps' ring around a ring (`Second`), an
    annulus: its sides over the columns and the tap rows, each its tap
    grown by the well's enclosure, outwards to the least width, each edge
    by the tap row that it stands from."""
    enclosure = tech.enclosure("nwell", "tap").sides
    least = tech.width("nwell")
    left, right = second.columns
    low, high = second.taps
    bottom, top = low.active, high.active
    x0 = min(left.x0 - enclosure, left.x1 + enclosure - least)
    x1 = max(right.x1 + enclosure, right.x0 - enclosure + least)
    y0 = min(bottom.y0 - enclosure, bottom.y1 + enclosure - least)
    y1 = max(top.y1 + enclosure, top.y0 - enclosure + least)
    sides = (Edge(low, y0), Edge(high, y1))
    return [
        (Shape("nwell", Rect(x0, y0, left.x1 + enclosure, y1)), sides),
        (Shape("nwell", Rect(right.x0 - enclosure, y0, x1, y1)), sides),
        (
            Shape("nwell", Rect(x0, y0, x1, bottom.y1 + enclosure)),
            (sides[0], Edge(low, bottom.y1 + enclosure)),
        ),
        (
            Shape("nwell", Rect(x0, top.y0 - enclosure, x1, y1)),
            (Edge(high, top.y0 - enclosure), sides[1]),
        ),
    ]


def _implants(
    tech: Tech, placed: Sequence[mos.Row], left: int, right: int
) -> list[tuple[Shape, tuple[Edge, Edge]]]:
    """Implants over each run of `placed`'s rows of one implant, from
    `left` to `right`, meeting halfway except at poly contact clearances,
    each with its edges (`Edge`)."""
    shapes: list[tuple[Shape, tuple[Edge, Edge]]] = []

    def runs(key: object) -> list[list[int]]:
        assert callable(key)
        out: list[list[int]] = []
        for i, r in enumerate(placed):
            if out and key(placed[out[-1][-1]]) == key(r):
                out[-1].append(i)
            else:
                out.append([i])
        return out

    implant_runs = runs(lambda r: implant_of(r.kind))
    for run in implant_runs:
        layer = implant_of(placed[run[0]].kind)
        enclosure = max(
            tech.enclosure(layer, _active_layer(placed[i].kind)).sides for i in run
        )
        band = _run_band(tech, placed, run)
        spans = [band]
        if layer == "pplus" and tech.rules.mos.poly_contact_to_pplus_nm:
            spans = _pplus_spans(tech, placed, run, band)
        x0, x1 = left - enclosure, right + enclosure
        # A butted row is a run of its own (`checking`): its implant stops at
        # its butting edges, and its taps' implant, the other, runs from each
        # to the run's edge across the whole band, which meets its
        # neighbours', of the taps' implant.
        butts = [b for i in run for b in placed[i].butts]
        if butts:
            other = "pplus" if layer == "nplus" else "nplus"
            reach = tech.enclosure(other, "tap").sides
            diffusion = placed[run[0]].active
            beside = [band]
            if other == "pplus" and tech.rules.mos.poly_contact_to_pplus_nm:
                # Cut where the runs' p+ is, around every row's gate
                # contacts, so that it meets theirs or keeps their space.
                beside = [
                    span
                    for span in _pplus_cuts(tech, placed, band)
                    if any(span[0] < b.y1 and b.y0 < span[1] for b in butts)
                ]
            for butt in butts:
                if not any(
                    lo <= butt.y0 - reach and butt.y1 + reach <= hi
                    for lo, hi, _, _ in beside
                ):
                    raise TechError(
                        f"{other} implant can't enclose a butted tap {butt} by "
                        f"{reach} nm between the rows' gate contacts"
                    )
                if butt.x1 <= diffusion.x0:
                    x0 = butt.x1
                    shapes.extend(
                        (Shape(other, Rect(left - reach, lo, x0, hi)), (e, f))
                        for lo, hi, e, f in beside
                    )
                else:
                    x1 = butt.x0
                    shapes.extend(
                        (Shape(other, Rect(x1, lo, right + reach, hi)), (e, f))
                        for lo, hi, e, f in beside
                    )
        shapes.extend(
            (Shape(layer, Rect(x0, lo, x1, hi)), (e, f)) for lo, hi, e, f in spans
        )
    return shapes


def _run_band(tech: Tech, placed: Sequence[mos.Row], run: Sequence[int]) -> _Band:
    """The implant of `placed`'s rows of `run`, from its first row's reach
    below to its last's above, but halfway to a neighbouring run's, which it
    meets there so that none is left between them, its edge read at the
    farther row's reach (`Edge`)."""
    first, last = placed[run[0]], placed[run[-1]]
    low = Edge(first, first.active.y0 - implant_reach(tech, first)[0])
    high = Edge(last, last.active.y1 + implant_reach(tech, last)[1])
    bottom, top = low.y, high.y
    if run[0] > 0:
        below = placed[run[0] - 1]
        bottom = _boundary(tech, below, first)
        low = Edge(below, below.active.y1 + implant_reach(tech, below)[1])
    if run[-1] < len(placed) - 1:
        above = placed[run[-1] + 1]
        top = _boundary(tech, last, above)
        high = Edge(above, above.active.y0 - implant_reach(tech, above)[0])
    return bottom, top, low, high


def _columned(
    tech: Tech, implants: Sequence[_Edged], ring: RingColumns
) -> list[_Edged]:
    """`implants` with a guard ring's columns' implant (`RingColumns`)
    over its columns' taps, enclosing them, from the bottom of its taps to
    their top and across to where it meets the other implant, left and
    right, which stands there only between (`_cut`): the rows that the
    ring surrounds are within it, and no other row beside them. The
    columns' bottom and top are the ring's bottom and top tap rows'."""
    layer = ring.layer
    other = "nplus" if layer == "pplus" else "pplus"
    reach = tech.enclosure(layer, "tap").sides
    left, right = ring.taps
    y0, y1 = left.y0 - reach, left.y1 + reach
    span = (Edge(ring.rows[0], y0), Edge(ring.rows[1], y1))
    x0, x1 = ring.meeting
    shapes: list[_Edged] = []
    for s, edges in implants:
        if s.layer != other or s.rect.y1 <= y0 or s.rect.y0 >= y1:
            shapes.append((s, edges))
        else:
            shapes += _cut(s, edges, span, ring.meeting)
    shapes += [
        (Shape(layer, Rect(left.x0 - reach, y0, x0, y1)), span),
        (Shape(layer, Rect(x1, y0, right.x1 + reach, y1)), span),
    ]
    return shapes


def _cut(
    s: Shape,
    edges: tuple[Edge, Edge],
    span: tuple[Edge, Edge],
    meeting: tuple[int, int],
) -> list[_Edged]:
    """``s``, an implant with its ``edges``, cut by a guard ring's columns
    of the other implant, which stand from the bottom of ``span`` to its
    top (`_columned`): below and above them, and between where their
    implant meets it (``meeting``). Each piece keeps ``s``'s edge where it
    keeps its bottom or top, and takes the columns' where they cut it."""
    r = s.rect
    (low, high), (below, above) = edges, span
    y0, y1 = below.y, above.y
    x0, x1 = meeting
    out: list[_Edged] = []
    if r.y0 < y0:
        out.append((Shape(s.layer, Rect(r.x0, r.y0, r.x1, y0), s.net), (low, below)))
    if r.y1 > y1:
        out.append((Shape(s.layer, Rect(r.x0, y1, r.x1, r.y1), s.net), (above, high)))
    lo, hi = max(r.x0, x0), min(r.x1, x1)
    if lo < hi:
        cut = Rect(lo, max(r.y0, y0), hi, min(r.y1, y1))
        kept = (low if r.y0 >= y0 else below, high if r.y1 <= y1 else above)
        out.append((Shape(s.layer, cut, s.net), kept))
    return out


# A band of implant from its bottom to its top, each edge by the row that
# sets it (`Edge`).
_Band = tuple[int, int, Edge, Edge]


def _pplus_cuts(tech: Tech, placed: Sequence[mos.Row], band: _Band) -> list[_Band]:
    """`band` of p+ cut across its full width around all rows' gate
    contacts, each cut a contact and two clearances tall, each edge that a
    cut makes set by its contact's row."""
    clearance = tech.rules.mos.poly_contact_to_pplus_nm
    cut = tech.cut("contact").size_nm + 2 * clearance
    space = tech.space("pplus")
    if cut < space:
        raise TechError(
            f"{tech.name}'s poly_contact_to_pplus_nm of {clearance} nm leaves "
            f"a cut {cut} nm tall, below p+ implant's {space} nm space"
        )
    bottom, top, edge, high = band
    blocked = sorted(
        (c.y0 - clearance, c.y1 + clearance, k)
        for k, row in enumerate(placed)
        for c in poly_contacts(row)
    )
    spans: list[_Band] = []
    for lo, hi, k in blocked:
        if lo >= top:
            break
        if lo > bottom:
            spans.append((bottom, lo, edge, Edge(placed[k], lo)))
        if hi > bottom:
            bottom, edge = hi, Edge(placed[k], hi)
    if bottom < top:
        spans.append((bottom, top, edge, high))
    return spans


def _pplus_spans(
    tech: Tech, placed: Sequence[mos.Row], run: Sequence[int], band: _Band
) -> list[_Band]:
    """Split a p+ run across its full width around all rows' gate contacts.
    Each cut is a contact and two clearances tall (on SKY130,
    0.39 um, wider than psdm.2's 0.38 um). Keep only bands with diffusion:
    isolated scraps at a run's ends need no implant and may be too narrow.
    """
    spans = _pplus_cuts(tech, placed, band)
    kept = [
        (lo, hi, e, f)
        for lo, hi, e, f in spans
        if any(lo <= placed[i].active.y0 and placed[i].active.y1 <= hi for i in run)
    ]
    for i in run:
        row = placed[i]
        enclosure = tech.enclosure("pplus", _active_layer(row.kind)).sides
        assert any(
            lo <= row.active.y0 - enclosure and row.active.y1 + enclosure <= hi
            for lo, hi, _, _ in kept
        ), (
            f"p+ implant does not enclose {row.kind} diffusion {row.active} by {enclosure} nm"
        )
    return kept


def _well_reach(tech: Tech, row: mos.Row) -> int:
    """How far the well of a row in one reaches past its diffusion."""
    return tech.enclosure("nwell", _active_layer(row.kind)).sides


# A well's bottom and top, and the rows whose enclosures set them.
_Well = tuple[int, int, mos.Row, mos.Row]


def _well_spans(tech: Tech, rows: Sequence[mos.Row]) -> list[_Well]:
    """The well of each run of `rows` in one, as far as its first and last
    rows' enclosures of their diffusion reach, and those rows. (Each has a
    PMOS row and its tap, so it is wider than a well's minimum.)"""
    spans: list[_Well] = []
    previous = False
    for row in rows:
        inside = in_well(row.kind)
        if inside:
            top = row.active.y1 + _well_reach(tech, row)
            if previous:
                spans[-1] = (spans[-1][0], top, spans[-1][2], row)
            else:
                spans.append((row.active.y0 - _well_reach(tech, row), top, row, row))
        previous = inside
    return spans


def _boundary(tech: Tech, a: mos.Row, b: mos.Row) -> int:
    """Where the implants of rows `a` (below) and `b` (above) meet: halfway
    between the edges they must reach."""
    top = a.active.y1 + implant_reach(tech, a)[1]
    bottom = b.active.y0 - implant_reach(tech, b)[0]
    return tech.snap_down((top + bottom) // 2)
