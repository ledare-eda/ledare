"""The rows' places one above the other (`native_offsets`), and the
implants and wells over them once placed (`implants_and_wells`).

`native_offsets` gives each row, bottom up, the y it is moved by from its
own coordinates (turned as placed), on the grid, the bottom row's 0. The
gap between two rows is from the lower row's `top` to the upper's
`bottom` (a row's extent, which routing starts beyond), and a row is as
close above the one below as all of these allow:

* the gap asked for below it: native placement's stated gap
  (`Layout.place_rows`), or the rows engine's channel, its tracks with a
  `Dimensions.margin` from each row's edge to the centre of the track
  nearest it (`drawing.stack`);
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
* a new well keeps the space of wells from the last one below, as if they
  were on different nets.

A row's kind (`mos.Row.kind`) says what it needs: NMOS rows and well taps
are on n+ implant ("nplus") and the others on p+ ("pplus"), taps'
diffusion is "tap" and transistors' "diff", and PMOS rows and well taps
are in an n-well (`planning.in_well`). `implants_and_wells` draws each
run of rows of one implant under one implant shape, meeting the runs below
and above halfway, and each run of rows in a well in one n-well, both
across all the rows' diffusion and past it by their enclosure.
"""

from __future__ import annotations

from collections.abc import Callable, Sequence

from ic.ledare.layout import mos
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows.planning import in_well
from ic.ledare.layout.tech import Tech, TechError


def native_offsets(
    tech: Tech, built: Sequence[mos.Row], gaps: Sequence[int]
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
        # Rules between the two rows' shapes: the space between shapes of
        # one layer, and the rules between layers.
        tops = _extremes(a.shapes, max, lambda r: r.y1)
        bottoms = _extremes(b.shapes, min, lambda r: r.y0)
        for la, top in tops.items():
            for lb, bottom in bottoms.items():
                space = _space(tech, la, lb)
                if la == lb and space:
                    # Wide metal, such as a rail of a stated width
                    # (place_rows's rail_widths), keeps more from the layer's other
                    # shapes.
                    space = max(
                        space, _wide_space(tech, a, la), _wide_space(tech, b, la)
                    )
                if space:
                    gap = max(gap, space - (bottom - b.bottom) - (a.top - top))
        # Between diffusion of different implants or wells.
        gap = max(
            gap,
            _active_gap(tech, a, b) - (b.active.y0 - b.bottom) - (a.top - a.active.y1),
        )
        offset = offsets[-1] + a.top + gap - b.bottom
        # A new well, apart from the last one below. (Wells on the same net
        # may be nearer on some PDKs; the layer's space is for any two.)
        wells = [j for j in range(i) if in_well(built[j].kind)]
        if in_well(b.kind) and not in_well(a.kind) and wells:
            c = built[wells[-1]]
            top = offsets[wells[-1]] + c.active.y1 + _well_reach(tech, c)
            bottom = top + tech.space("nwell") + _well_reach(tech, b)
            offset = max(offset, bottom - b.active.y0)
        offsets.append(tech.snap_up(offset))
    return offsets


def _wide_space(tech: Tech, row: mos.Row, layer: str) -> int:
    """The space that `row`'s wide metal on `layer` keeps from the layer's
    other shapes, where it has any (`Tech.wide_space`); else 0."""
    if not tech.is_conductor(layer) or tech.is_cut(layer):
        return 0
    return max(
        (
            tech.wide_space(layer, min(s.rect.width, s.rect.height))
            for s in row.shapes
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


def _space(tech: Tech, a: str, b: str) -> int:
    """The space rows' shapes on layers `a` and `b` must keep, or 0."""
    if a in _IMPLANTS or b in _IMPLANTS:
        return 0
    if a == b:
        return tech.cut(a).space_nm if tech.is_cut(a) else tech.layer(a).min_space_nm
    # A rule between two layers is given once, either way round.
    for layer, other in ((a, b), (b, a)):
        try:
            return tech.space(layer, other)
        except TechError:
            pass
    return 0


def _implant(kind: str) -> str:
    return "nplus" if kind in ("nmos", "ntap") else "pplus"


def _active_layer(kind: str) -> str:
    return "tap" if kind in ("ptap", "ntap") else "diff"


def _implant_reach(tech: Tech, row: mos.Row) -> tuple[int, int]:
    """How far a row's implant reaches below and above its diffusion: as
    far as it must enclose the diffusion, and for transistors, as far along
    the gates' poly as the other implant must keep off it."""
    enclosure = tech.enclosure(_implant(row.kind), _active_layer(row.kind)).sides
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
    if _implant(a.kind) != _implant(b.kind):
        need = max(need, _implant_reach(tech, a)[1] + _implant_reach(tech, b)[0])
    if in_well(a.kind) != in_well(b.kind):
        inside, outside = (la, lb) if in_well(a.kind) else (lb, la)
        need = max(
            need, tech.enclosure("nwell", inside).sides + tech.space("nwell", outside)
        )
    return need


def implants_and_wells(tech: Tech, placed: Sequence[mos.Row]) -> list[Shape]:
    """Implants over each run of rows of one implant, and wells over each
    run of rows in a well, from edge to edge of the rows."""
    shapes: list[Shape] = []
    left = min(r.active.x0 for r in placed)
    right = max(r.active.x1 for r in placed)

    def runs(key: object) -> list[list[int]]:
        assert callable(key)
        out: list[list[int]] = []
        for i, r in enumerate(placed):
            if out and key(placed[out[-1][-1]]) == key(r):
                out[-1].append(i)
            else:
                out.append([i])
        return out

    implant_runs = runs(lambda r: _implant(r.kind))
    for run in implant_runs:
        layer = _implant(placed[run[0]].kind)
        enclosure = max(
            tech.enclosure(layer, _active_layer(placed[i].kind)).sides for i in run
        )
        bottom = placed[run[0]].active.y0 - _implant_reach(tech, placed[run[0]])[0]
        top = placed[run[-1]].active.y1 + _implant_reach(tech, placed[run[-1]])[1]
        # Meet the neighbouring runs' implants halfway, so that none is left
        # between them.
        if run[0] > 0:
            below = placed[run[0] - 1]
            bottom = _boundary(tech, below, placed[run[0]])
        if run[-1] < len(placed) - 1:
            above = placed[run[-1] + 1]
            top = _boundary(tech, placed[run[-1]], above)
        shapes.append(
            Shape(layer, Rect(left - enclosure, bottom, right + enclosure, top))
        )
    enclosure = max(
        (_well_reach(tech, r) for r in placed if in_well(r.kind)), default=0
    )
    for bottom, top in _well_spans(tech, placed):
        shapes.append(
            Shape("nwell", Rect(left - enclosure, bottom, right + enclosure, top))
        )
    return shapes


def _well_reach(tech: Tech, row: mos.Row) -> int:
    """How far the well of a row in one reaches past its diffusion."""
    return tech.enclosure("nwell", _active_layer(row.kind)).sides


def _well_spans(tech: Tech, rows: Sequence[mos.Row]) -> list[tuple[int, int]]:
    """The bottom and top of the well of each run of `rows` in one: as far
    as its first and last rows' enclosures of their diffusion reach. (Each
    has a PMOS row and its tap, so it is wider than a well's minimum.)"""
    spans: list[tuple[int, int]] = []
    previous = False
    for row in rows:
        inside = in_well(row.kind)
        if inside:
            top = row.active.y1 + _well_reach(tech, row)
            if previous:
                spans[-1] = (spans[-1][0], top)
            else:
                spans.append((row.active.y0 - _well_reach(tech, row), top))
        previous = inside
    return spans


def _boundary(tech: Tech, a: mos.Row, b: mos.Row) -> int:
    """Where the implants of rows `a` (below) and `b` (above) meet: halfway
    between the edges they must reach."""
    top = a.active.y1 + _implant_reach(tech, a)[1]
    bottom = b.active.y0 - _implant_reach(tech, b)[0]
    return tech.snap_down((top + bottom) // 2)
