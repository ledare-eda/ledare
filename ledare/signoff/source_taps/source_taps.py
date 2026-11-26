"""The source's distance to its taps' check of a finished cell: each of the
block's own fingers whose source is off its body, against the least
distance at which the rows stack a tap row beside its row, in the sign-off
report's findings.

GF180MCU's 14.3.4 item 3 asks to "Use butted source and substrate contacts
as much as possible. If because of required body bias reason they cannot be
butted then keep minimum distance between source active region and the
substrate-tap active regions", a guideline that states no figure. Its
first half is LU.8's, which the butted taps' check holds
(signoff/butted_taps/butted_taps.py).
The check reads the second as: a source that the rows can't butt, as its
net isn't its body's, stands no further from the nearest tap of its region
than the rows would stack a tap row beside its row. That least distance is
what the rows' stacking puts between them with no gap asked for
(`redrawing.least_gap`), of the rows as the rows draw them, no shape of the
cell's metal read (`_Rows`), at the poly and diffusion figures that the
block states keep the PDK's least (`scoped`): the row, of those that the
cell records (cell.proto's `TransistorRow`) the one whose diffusion holds
the finger's channel, as the rows draw it from its plan
(`redrawing.row`), turned as it stands, its heads on the nets that
keep single cuts one cut; and the tap as the rows draw it, in its own
cell, a placed block's where its placement puts it (`_Part`): a tap row
that the cell records (`TapRow`), of its rows of contacts and its rail's
height (`mos.tap_row`), a guard ring's column between its ring's tap rows
(`redrawing.columns`), or a butted tap, as its row draws it, which
stands against the diffusion of the source's own row, and as the rows
stack its row beside another. Each row and tap so drawn again is held to
what the cell drew there (`_Part._held`): the row's diffusion, with every
diffusion drawn joined to it, its contacts, and the tap's diffusion
exactly, and every other shape of either within what the cell drew on
its layer, as a larger shape could only raise the limit and a smaller one
errs towards a finding. Where one isn't, and where a held finger stands
in no recorded row or its nearest tap is none that the rows drew, the
check can't draw it again: a RebuildError, which the sign-off report
gives as the check's error, never a limit. A source stands that far from
such a tap
row and on from the row's edge as far as it stands within its row, a
narrower finger's further than a wider one's; the distance alone is
measured, diffusion to diffusion, which routing doesn't draw. So a tap row
beside the row passes, and one that a stated gap, routing tracks, another
row or a passive row stands between fails, as does a source whose nearest
tap stands beyond its row's end or corner, further than a row beside it
would, whatever routing joins the row to the tap or widens the metal of
either.

Each finger of the block's own MOSFETs whose source and drain are two nets
neither of which is its body's is held, by its source's region of
diffusion, from its gate to the next gate or the run's end, and the
nearest tap of its region, as the tap distance reads a region
(layout/rows/taps/taps.py): an
n-well's taps, in the n-wells that touch, for a finger in one, and the
substrate's outside every well. A tap beside the region across the row is
measured across it; one beyond its end along it; one at a corner as one
beside it. The finding is the device's worst finger: the distance as its
value, the source's least as its limit, their ratio above 1. Its item is
the device, "M3"; a placed block's fingers are its own layout's, which its
own sign-off holds. The descriptor's answer says whether it runs: by its
rule (`limits`); one that is unchecked the report lists without a
finding.

The geometry of what the check reads is the crate `source_taps`'
(source_taps.rs), which this module calls through the sign-off report's
extension, `ledare.signoff._report` (proposals/layout_in_rust.md, step
15f): the taps under their implants and wells, each source's region and
nearest tap, the fingers of each recorded row, and whether a row or a tap
drawn again is the cell's. The rows and the taps are drawn again through
the rows' crate as before (`redrawing`, `mos.tap_row`), and each source's
region made, and refused, in the order that the Python made it. The
sign-off program reads the check of the cells read of their message in Rust,
through `signoff_cells` (signoff/cells/sources.rs, step 15g5b), which draws the rows
and the taps again through the rows' crate itself; this module's Python
stays for its tests until step 15j moves them."""

from __future__ import annotations

import math
from collections.abc import Callable, Sequence
from dataclasses import dataclass, field

from ledare.circuit import circuit_pb2
from ledare.layout import fingers as fingers_lib
from ledare.layout.cell import (
    Cell,
    GuardRingStatement,
    RowGroupRecord,
    Shape,
    SubcellScope,
    TapRowRecord,
    TransistorRowRecord,
)
from ledare.layout.devices import mos
from ledare.layout.geometry import Rect, Transform
from ledare.layout.rows import native, redrawing
from ledare.layout.rows.taps import taps as taps_lib
from ledare.layout.tech import Tech
from ledare.pdk import signoff_pb2
from ledare.signoff import _report, report_pb2
from ledare.signoff.cell_tree import rect as box

HAZARD = "source_tap_distance"


def _text(name: str) -> bytes:
    return name.encode("utf-8", "surrogatepass")


def _words(text: bytes) -> str:
    return text.decode("utf-8", "surrogatepass")


@dataclass(frozen=True)
class Source:
    """A finger's source off its body: its device, its region of diffusion,
    the nearest tap of its region (None where its region has none), how far
    it is, and how far a tap row that the rows stack beside its row, on the
    side that the tap stands ("top", "bottom", "left" or "right" of the
    row as drawn), would stand from it, in nm."""

    device: str
    net: str
    body: str
    region: Rect
    tap: Rect | None
    distance: float
    least: int
    side: str

    @property
    def ratio(self) -> float:
        """The distance's ratio to the least."""
        if self.tap is None:
            return math.inf
        return self.distance / self.least if self.least else math.inf


def sources(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    found: Sequence[fingers_lib.Finger] | None = None,
) -> list[Source]:
    """Each finger of the block's own MOSFETs in finished `cell`, whose
    circuit is `package`, whose source and drain are off its body (see the
    module's docstring), with the nearest tap of its region, flat, and the
    least distance at which the rows stack one beside its row. The cell's
    fingers are found where they aren't given. Raises a FingerError where
    its fingers can't be recognised, and a RebuildError where a row or a
    tap that it draws again isn't what the cell drew."""
    if found is None:
        found = fingers_lib.fingers(cell, package)
    modules = {m.name: m for m in package.modules}
    module = modules[package.top]
    devices = {
        d.name: d.mosfet
        for d in module.netlist.devices
        if d.WhichOneof("kind") == "mosfet"
    }
    held = {
        name: m for name, m in devices.items() if m.s != m.d and m.b not in (m.s, m.d)
    }
    if not held:
        return []
    flat = [s for _, s in cell.flat()]
    distances = taps_lib.Distances(taps_lib.Drawing.of(flat))
    by_region: dict[int | None, list[Rect]] = {}
    for tap in _taps(flat):
        by_region.setdefault(distances.region(tap), []).append(tap)
    rows = _Rows.of(tech, cell, package)
    recorded, unrecorded = rows.partitioned([f for f in found if not f.path])
    stray = sorted(
        {
            f.device
            for f in unrecorded
            if not f.dummy and f.device in held and f.source is not None
        }
    )
    if stray:
        raise RebuildError(
            f"the fingers of {', '.join(stray)} stand in no transistor row "
            "that the cell records, so their rows can't be drawn again"
        )
    # Each held finger's source's region, as its edges, of its row, and the
    # taps of its channel's region; then each one's nearest, at once, a
    # region that its edges don't make left to be refused at its turn.
    asked: list[
        tuple[
            _Part,
            TransistorRowRecord,
            fingers_lib.Finger,
            Rect | None,
            list[Rect],
            Sequence[int],
        ]
    ] = []
    for part, record, row in recorded:
        edges = _report.source_taps_regions(
            [
                (
                    box(f.channel),
                    box(f.diffusion),
                    f.direction == "y",
                    _low_side(f),
                )
                for f in row
            ]
        )
        for finger, edge in zip(row, edges, strict=True):
            mosfet = held.get(finger.device)
            if finger.dummy or mosfet is None or finger.source is None:
                continue
            region = _made(edge)
            candidates = (
                by_region.get(distances.region(finger.channel), [])
                if region is not None
                else []
            )
            asked.append((part, record, finger, region, candidates, edge))
    groups: list[list[Rect]] = []
    group_of: dict[int, int] = {}
    queries: list[tuple[tuple[int, int, int, int], int]] = []
    places: list[int] = []
    for k, (_, _, _, region, candidates, _) in enumerate(asked):
        if region is None or not candidates:
            continue
        if id(candidates) not in group_of:
            group_of[id(candidates)] = len(groups)
            groups.append(candidates)
        queries.append((box(region), group_of[id(candidates)]))
        places.append(k)
    nearest = dict(
        zip(
            places,
            _report.source_taps_nearest(queries, [[box(t) for t in g] for g in groups]),
            strict=True,
        )
    )
    out: list[Source] = []
    leasts: dict[tuple[int, int, Rect, str], int] = {}
    for k, (part, record, finger, region, candidates, edge) in enumerate(asked):
        mosfet = held[finger.device]
        if region is None:
            Rect(*edge)
            raise AssertionError("a region that its edges don't make is refused")
        if not candidates:
            out.append(
                Source(finger.device, mosfet.s, mosfet.b, region, None, math.inf, 0, "")
            )
            continue
        tap = candidates[nearest[k]]
        side = _side(finger, region, tap)
        # A part's own, as the Python kept them a part's row at a time: two
        # flattened subcells share their records' objects.
        key = (id(part), id(record), tap, side)
        if key not in leasts:
            leasts[key] = rows.least(part, record, tap, side, finger.region is not None)
        # The least from the row's edge facing the tap, and on from it to
        # the source, as far as the source stands within the row as it is
        # drawn again, whose diffusion is the cell's.
        least = leasts[key] + rows.within(part, record, region, side)
        out.append(
            Source(
                finger.device,
                mosfet.s,
                mosfet.b,
                region,
                tap,
                region.distance(tap),
                least,
                side,
            )
        )
    return out


def _low_side(finger: fingers_lib.Finger) -> bool:
    """Whether `finger`'s source is on its low side, as `_source_region`
    reads it: left of a gate along y, below one along x; any other, the
    high side's."""
    if finger.direction == "y":
        return finger.source == "left"
    return finger.source == "bottom"


def _made(edges: Sequence[int]) -> Rect | None:
    """The region of `edges`, or None where the Python's `Rect` refuses
    them, which its turn makes again so that it raises."""
    x0, y0, x1, y1 = edges
    if x0 < x1 and y0 < y1 and all(-(1 << 63) <= e < 1 << 63 for e in edges):
        return Rect(x0, y0, x1, y1)
    return None


class RebuildError(ValueError):
    """A row or a tap that the check draws again as the rows draw it isn't
    what the cell drew there, so its limit would be another's: the check
    can't measure the cell, which its report says, naming the row."""


def scoped(tech: Tech, cell: Cell) -> Tech:
    """`tech` as the rows drew `cell`'s rows: its poly and diffusion
    figures at the PDK's least where the block states so (`least_spaces`
    of "poly" or "diff"), which the cell records (`least_rows`)."""
    layers = {layer for s in cell.least_rows for layer in s.layers}
    if layers <= tech.least_rows:
        return tech
    out = Tech(tech.pdk)
    out.least_rows = set(tech.least_rows) | layers
    return out


def _taps(shapes: Sequence[Shape]) -> list[Rect]:
    """The taps of `shapes`, as the tap distance reads them
    (layout/rows/taps/taps.py): `tap`
    under `pplus` and in no `nwell`, or under `nplus` and in an `nwell`."""
    by_layer: dict[str, list[Rect]] = {}
    for shape in shapes:
        by_layer.setdefault(shape.layer, []).append(shape.rect)
    taps = by_layer.get("tap", [])
    found = _report.source_taps_taps(
        *(
            [box(r) for r in by_layer.get(layer, [])]
            for layer in ("tap", "pplus", "nplus", "nwell")
        )
    )
    return [taps[i] for i in found]


def _source_region(
    finger: fingers_lib.Finger, row: Sequence[fingers_lib.Finger]
) -> Rect:
    """`finger`'s source's region of diffusion: across its channel's width,
    from its gate to the nearest gate of `row` in its run on its source's
    side, or to the run's end."""
    edges = _report.source_taps_regions(
        [
            (
                box(f.channel),
                box(f.diffusion),
                f.direction == "y",
                _low_side(f),
            )
            for f in [finger, *(f for f in row if f is not finger)]
        ]
    )
    return Rect(*edges[0])


def _side(finger: fingers_lib.Finger, region: Rect, tap: Rect) -> str:
    """Where `tap` stands of `finger`'s row: across it, beside `region`, or
    at a corner, "top" or "bottom" of a row along x ("left" or "right" of
    one along y); beyond its end along it otherwise."""
    if finger.direction == "y":
        if tap.x1 <= region.x0 or tap.x0 >= region.x1:
            if tap.y0 < region.y1 and region.y0 < tap.y1:
                return "left" if tap.x1 <= region.x0 else "right"
        return "top" if tap.cy >= region.cy else "bottom"
    if tap.y1 <= region.y0 or tap.y0 >= region.y1:
        if tap.x0 < region.x1 and region.x0 < tap.x1:
            return "bottom" if tap.y1 <= region.y0 else "top"
    return "right" if tap.cx >= region.cx else "left"


_Turn = Callable[[Rect], Rect]


@dataclass(frozen=True)
class _Again:
    """A row or a tap drawn again as the rows draw it, where it stands in
    its cell: its shapes, its diffusion or tap, its kind, as `mos.Row`
    gives one, its rows of contacts, a tap's, and its butted taps, a
    row's."""

    shapes: tuple[Shape, ...]
    active: Rect
    kind: str
    contact_rows: int = 1
    butts: tuple[Rect, ...] = ()

    def placed(self, transform: Transform) -> _Again:
        """Where `transform` places its cell."""
        return _Again(
            tuple(s.transformed(transform) for s in self.shapes),
            transform.rect(self.active),
            self.kind,
            self.contact_rows,
            tuple(transform.rect(r) for r in self.butts),
        )

    def turned(self, turn: _Turn) -> mos.Row:
        """Turned by `turn`, its edge its diffusion's, as the stacking reads
        a row (`redrawing.least_gap`)."""
        active = turn(self.active)
        return mos.Row(
            shapes=[Shape(s.layer, turn(s.rect), s.net) for s in self.shapes],
            terminals=[],
            bottom=active.y0,
            top=active.y1,
            active=active,
            kind=self.kind,
            contact_rows=self.contact_rows,
        )


@dataclass(frozen=True)
class _Part:
    """A cell of the drawing, the top's or a block's that it places, where
    `transform` places it in the top's, and what the check draws again of
    it, each in its own coordinates and held to its own drawing (`_held`):
    each transistor row as the rows draw it from its plan, which the cell
    records (`redrawing.row`), turned as it stands, its heads on the
    nets that keep single cuts one cut, its butted taps among its shapes;
    each tap row that the cell records as the rows draw it
    (`mos.tap_row`), of its rows of contacts and its rail's height; and
    each guard ring's column as the rows draw it between its ring's tap
    rows (`redrawing.columns`). The rows are drawn at the poly and
    diffusion figures that the cell's block states keep the PDK's least
    (`scoped`)."""

    cell: Cell
    tech: Tech
    mosfets: dict[str, circuit_pb2.Mosfet]
    single: frozenset[str]
    transform: Transform
    drawn: _report.SourceTapsDrawing
    tap_records: dict[Rect, TapRowRecord]
    again: dict[Rect, _Again] = field(default_factory=dict)

    @staticmethod
    def of(
        tech: Tech, cell: Cell, module: circuit_pb2.Module, transform: Transform
    ) -> _Part:
        """Of `cell`, whose module is `module`, placed by `transform`, held
        to the shapes that its own drawing drew (`Shape.scope` ""), not a
        flattened subcell's, which its own part holds (`_scope_cell`)."""
        mosfets = {
            d.name: d.mosfet
            for d in [*module.netlist.devices, *cell.dummies]
            if d.WhichOneof("kind") == "mosfet"
        }
        drawn: dict[str, list[Rect]] = {}
        for shape in cell.shapes:
            if not shape.scope:
                drawn.setdefault(shape.layer, []).append(shape.rect)
        return _Part(
            cell,
            scoped(tech, cell),
            mosfets,
            frozenset(net for s in cell.single_cuts if not s.at for net in s.nets),
            transform,
            _report.SourceTapsDrawing(
                [
                    (_text(layer), [box(r) for r in rects])
                    for layer, rects in drawn.items()
                ]
            ),
            {r.tap: r for r in cell.tap_rows},
        )

    def row(self, record: TransistorRowRecord) -> _Again:
        """The row that the cell records, `record`, drawn again from its
        plan, turned over where its sources and drains face down, and moved
        to where its diffusion stands, held to the cell's drawing: its
        diffusion and every diffusion drawn joined to it, and its contacts,
        exactly, and its other shapes within the cell's."""
        if record.active in self.again:
            return self.again[record.active]

        def groups(recorded: Sequence[RowGroupRecord]) -> list[mos.Group]:
            return [
                mos.Group(
                    g.device,
                    self.mosfets[g.device],
                    g.fingers,
                    flipped=g.flipped,
                    matched=g.matched,
                )
                for g in recorded
            ]

        plan = native.MosRow(
            None,
            groups(record.groups),
            record.symmetric,
            groups(record.images),
            record.up,
            record.dummies,
            record.butted,
            record.marks,
        )
        built = redrawing.row(
            self.tech, plan, self.single, (record.active.x0, record.active.y0)
        )
        devices = ", ".join(dict.fromkeys(g.device for g in record.groups))
        what = f"the row of {devices} at {record.active}"
        if built.active != record.active:
            raise RebuildError(
                f"{what}, drawn again from its plan, spans {built.active}"
            )
        self._held(what, built.shapes, ("diff", "contact"))
        again = _Again(
            tuple(built.shapes), built.active, built.kind, butts=tuple(built.butts)
        )
        self.again[record.active] = again
        return again

    def tap(
        self, tap: Rect, in_well: bool
    ) -> tuple[_Again, TransistorRowRecord | None]:
        """`tap`, one of the cell's own, as the rows draw it, where it
        stands in the cell, held to the cell's drawing, with the row whose
        butted tap it is, else None: a tap row that the cell records, of its
        rows of contacts and its rail's height; a guard ring's column,
        between its ring's tap rows; or a butted tap of a transistor row
        that the cell records, its row as the rows draw it, which the rows
        stack as they stack the row; any other tap, one that the rows didn't
        draw, a RebuildError, as the check can't draw it again."""
        kind = "ntap" if in_well else "ptap"
        record = self.tap_records.get(tap)
        ring = next(
            (
                r
                for r in self.cell.guard_rings
                if any(tap.contains(c) and c.overlaps(tap) for c in (r.left, r.right))
            ),
            None,
        )
        if record is not None:
            if tap not in self.again:
                built = self._tap_row(kind, tap, record)
                again = _Again(
                    tuple(built.shapes), built.active, kind, record.contact_rows
                )
                self._exact(f"the tap row at {tap}", again, tap)
            return self.again[tap], None
        if ring is not None:
            if tap not in self.again:
                self._exact(
                    f"the column of ring {ring.name} at {tap}",
                    self._column(kind, tap, ring),
                    tap,
                )
            return self.again[tap], None
        for row in self.cell.transistor_rows:
            if not tap.touches(row.active):
                continue
            built = self.row(row)
            if tap in built.butts:
                return built, row
        raise RebuildError(
            f"the tap at {tap}, a held source's nearest, is no tap row, guard "
            "ring's column or butted tap that the rows drew and the cell "
            "records, so it can't be drawn again"
        )

    def _exact(self, what: str, again: _Again, tap: Rect) -> None:
        """Holds `again`, drawn again of the tap `tap`, to the cell's
        drawing, its tap exactly, and keeps it."""
        if again.active != tap:
            raise RebuildError(f"{what}, drawn again, spans {again.active}")
        self._held(what, again.shapes, ("tap",))
        self.again[tap] = again

    def _tap_row(self, kind: str, tap: Rect, record: TapRowRecord) -> mos.Row:
        """The tap row that the cell records at `tap`, `record`, as the rows
        draw it (rows/native.rs's `tap_row`): the least rail that holds its contacts,
        or as tall as the cell records it, where taller, from its tap's
        bottom."""
        built = mos.tap_row(
            self.tech,
            kind,
            "",
            tap.x0,
            tap.x1,
            contact_rows=record.contact_rows,
            height=tap.height,
        )
        assert built.rail is not None
        if record.rail_height > built.rail.height:
            built = mos.tap_row(
                self.tech,
                kind,
                "",
                tap.x0,
                tap.x1,
                record.rail_height,
                contact_rows=record.contact_rows,
                height=tap.height,
            )
        return redrawing.moved(built, 0, tap.y0)

    def _column(self, kind: str, tap: Rect, ring: GuardRingStatement) -> _Again:
        """The column of `ring` whose tap is `tap`, as the rows draw a
        ring's columns between its net's tap rows, which the cell records
        (`redrawing.columns`), of its top tap row's rows of contacts and
        rail."""
        recorded = {r.tap: r for r in self.cell.tap_rows}
        top = recorded.get(ring.top)
        if top is None:
            raise RebuildError(
                f"ring {ring.name}'s top tap row at {ring.top} isn't one that "
                f"the cell records, so its column at {tap} can't be drawn again"
            )
        across = (ring.left.x0, ring.right.x1)
        rows = sorted(
            (
                (t, r)
                for t, r in recorded.items()
                if (t.x0, t.x1) == across
                and ring.bottom.y0 <= t.y0
                and t.y1 <= ring.top.y1
            ),
            key=lambda tr: tr[0].y0,
        )
        taps = [self._tap_row(kind, t, r) for t, r in rows]
        drawn = redrawing.columns(
            self.tech,
            (ring.left.x0, ring.right.x0),
            kind,
            ring.net,
            top.contact_rows,
            top.rail_height,
            ring.left.width,
            taps,
        )
        shapes = [s for s in drawn if s.rect.overlaps(tap) or s.rect.touches(tap)]
        (column,) = [s.rect for s in shapes if s.layer == "tap"]
        return _Again(tuple(shapes), column, kind, top.contact_rows)

    def _held(self, what: str, shapes: Sequence[Shape], exact: Sequence[str]) -> None:
        """Holds `shapes`, a row's or a tap's drawn again where it stands, to
        the cell's own drawing: on each layer of `exact`, its shapes there
        are the cell's, no more and no fewer, of diffusion every rectangle
        that the cell draws joined to it, of another layer every one within
        their bound; and every other shape of it lies within what the cell
        drew on its layer, as a larger shape could only raise the limit,
        and a smaller one errs towards a finding. A RebuildError, naming
        `what`, where they aren't."""
        wrong = [
            f"its {_words(layer)} isn't the cell's"
            if at is None
            else f"its {_words(layer)} at {Rect(*at)} isn't all drawn"
            for layer, at in self.drawn.held(
                [(_text(s.layer), box(s.rect)) for s in shapes],
                [_text(layer) for layer in exact],
            )
        ]
        if wrong:
            raise RebuildError(
                f"{what}, drawn again as the rows draw it, isn't the cell's: "
                + "; ".join(dict.fromkeys(wrong))
            )


@dataclass(frozen=True)
class _Rows:
    """What the check draws again of the drawing's rows and taps, by the
    cells that draw them (`_Part`), the top's first, then those of the
    subcells that the top's drawing flattened (`Cell.subcells`), each in its
    own frame, its records held to the top's drawing there, and the
    blocks that it places; the top's and its subcells' parts (`own`), whose
    rows hold the top's own fingers; and where each tap of the drawing
    stands in the cell or the subcell whose records drew it."""

    parts: tuple[_Part, ...]
    own: tuple[_Part, ...]
    taps: dict[Rect, tuple[_Part, Rect]]

    @staticmethod
    def of(tech: Tech, cell: Cell, package: circuit_pb2.Package) -> _Rows:
        """Of `cell`, the top's, of the subcells that its drawing flattened,
        and of every block that it places, at any depth, and theirs, whose
        circuit is `package`. A tap is the part's whose drawing drew it, a
        flattened subcell's or its cell's (`Shape.scope`)."""
        modules = {m.name: m for m in package.modules}
        parts: list[_Part] = []
        taps: dict[Rect, tuple[_Part, Rect]] = {}

        def walk(part: Cell, transform: Transform) -> list[_Part]:
            if part.external is not None or part.name not in modules:
                return []
            module = modules[part.name]
            own = _Part.of(tech, part, module, transform)
            parts.append(own)
            held: dict[str, tuple[_Part, Transform]] = {}
            for scope in part.subcells:
                scoped = _Part.of(
                    tech,
                    _scope_cell(part, scope),
                    module,
                    scope.transform.then(transform),
                )
                parts.append(scoped)
                held[scope.path] = (scoped, scope.transform.inverse())
            # A tap is the part's whose drawing drew it (`Shape.scope`).
            for shape in part.shapes:
                if shape.layer != "tap":
                    continue
                if shape.scope in held:
                    scoped, back = held[shape.scope]
                    taps[transform.rect(shape.rect)] = (scoped, back.rect(shape.rect))
                else:
                    taps[transform.rect(shape.rect)] = (own, shape.rect)
            for instance in part.instances:
                walk(instance.cell, instance.transform.then(transform))
            return [own, *(scoped for scoped, _ in held.values())]

        own = walk(cell, Transform())
        return _Rows(tuple(parts), tuple(own), taps)

    def partitioned(
        self, found: Sequence[fingers_lib.Finger]
    ) -> tuple[
        list[tuple[_Part, TransistorRowRecord, list[fingers_lib.Finger]]],
        list[fingers_lib.Finger],
    ]:
        """The top's own fingers `found` by the transistor rows that the top
        and the subcells that its drawing flattened record, whose diffusion
        holds their channels where it stands in the top, each with the part
        that records it, along each, and those that none holds."""
        records = [
            (part, record) for part in self.own for record in part.cell.transistor_rows
        ]
        rows, left = _report.source_taps_partitioned(
            [box(part.transform.rect(record.active)) for part, record in records],
            [box(f.channel) for f in found],
        )
        out = [
            (part, record, sorted((found[f] for f in held), key=lambda f: f.channel.x0))
            for (part, record), held in zip(records, rows, strict=True)
            if held
        ]
        return out, [found[f] for f in left]

    def least(
        self,
        part: _Part,
        record: TransistorRowRecord,
        tap: Rect,
        side: str,
        in_well: bool,
    ) -> int:
        """The least distance at which the rows stack `tap`'s row beside the
        row that `part`, the top's or a flattened subcell's, records,
        `record`, on `side` (`redrawing.least_gap`): of the row and of the
        tap as the rows draw them, each where its cell stands, turned so
        that the tap stands above the row; on the grid. A butted tap of the
        row itself stands where the rows butt it, against its diffusion:
        none."""
        holder, own = self.taps[tap]
        again, butted = holder.tap(own, in_well)
        if holder is part and butted == record:
            return 0
        turn = _TURNS[side]
        lower = part.row(record).placed(part.transform).turned(turn)
        placed = again.placed(holder.transform)
        upper = placed.turned(turn)
        # A butted tap's row stands where the rows stack it, and the tap on
        # from its diffusion's edge as far as the row draws it.
        on = turn(tap).y0 - turn(placed.active).y0 if butted is not None else 0
        gap = redrawing.least_gap(part.tech, lower, upper)
        return part.tech.snap_up(max(0, gap + on))

    def within(
        self, part: _Part, record: TransistorRowRecord, region: Rect, side: str
    ) -> int:
        """How far `region`, a source's, stands within the row that `part`
        records, `record`, as it is drawn again where it stands, from its
        diffusion's edge on `side`, its edge facing the tap."""
        turn = _TURNS[side]
        active = part.transform.rect(part.row(record).active)
        return max(0, turn(active).y1 - turn(region).y1)


def _scope_cell(cell: Cell, scope: SubcellScope) -> Cell:
    """A cell of what the check draws again of `scope`, a subcell that
    `cell`'s drawing flattened, in its frame: the shapes of `cell` that its
    own drawing drew (`Shape.scope`), the cell's dummies, and the subcell's
    records of rows, taps and rings, its rows' least figures and its
    statements of single cuts. Its shapes are its own drawing's, of the
    scope "", as `_Part` holds a part to its own."""
    back = scope.transform.inverse()
    view = Cell(f"{cell.name}/{scope.path}")
    view.shapes = [
        s.transformed(back).replace(scope="")
        for s in cell.shapes
        if s.scope == scope.path
    ]
    view.dummies = list(cell.dummies)
    view.transistor_rows = list(scope.transistor_rows)
    view.tap_rows = list(scope.tap_rows)
    view.guard_rings = list(scope.guard_rings)
    view.least_rows = list(scope.least_rows)
    view.single_cuts = list(scope.single_cuts)
    return view


def _same(rect: Rect) -> Rect:
    return rect


def _flip(rect: Rect) -> Rect:
    """Turned over, what stood below above."""
    return Rect(rect.x0, -rect.y1, rect.x1, -rect.y0)


def _left(rect: Rect) -> Rect:
    """Turned a quarter clockwise, what stood left above."""
    return Rect(rect.y0, -rect.x1, rect.y1, -rect.x0)


def _right(rect: Rect) -> Rect:
    """Turned a quarter anticlockwise, what stood right above."""
    return Rect(-rect.y1, rect.x0, -rect.y0, rect.x1)


# How each side's shapes are turned so that what stands there is above.
_TURNS: dict[str, Callable[[Rect], Rect]] = {
    "top": _same,
    "bottom": _flip,
    "left": _left,
    "right": _right,
}


def findings(
    hazard: signoff_pb2.SourceTapDistance, measured: Sequence[Source]
) -> list[report_pb2.SignoffFinding]:
    """The findings of the source's distance to its taps of the fingers that
    `sources` measured, `measured`: each device with a finger whose source
    stands further from the nearest tap of its region than the rows stack a
    tap row beside its row, by its worst finger, once; none where the PDK
    doesn't answer the hazard by its rule."""
    if hazard.WhichOneof("answer") != "limits":
        return []
    worst: dict[str, Source] = {}
    for source in measured:
        if source.ratio <= 1:
            continue
        if source.device not in worst or source.ratio > worst[source.device].ratio:
            worst[source.device] = source
    out: list[report_pb2.SignoffFinding] = []
    for device, source in sorted(worst.items()):
        finding = report_pb2.SignoffFinding(
            hazard=HAZARD,
            item=device,
            source=hazard.source,
            guideline=hazard.guideline,
        )
        if source.tap is None:
            finding.context = (
                f"its source on {source.net}, off its body's {source.body}, has no "
                f"tap of its region; {hazard.limits.rule} asks for the least "
                "distance to its taps where a source can't be butted"
            )
        else:
            finding.value = source.distance / 1000
            finding.limit = source.least / 1000
            finding.ratio = source.ratio
            finding.unit = "um"
            finding.x_um = source.region.cx / 1000
            finding.y_um = source.region.cy / 1000
            finding.context = (
                f"its source on {source.net}, off its body's {source.body}, stands "
                f"{source.distance / 1000:g} um from its nearest tap, at its "
                f"row's {source.side}, where a tap row that the rows stack "
                f"beside its row would stand {source.least / 1000:g} um from it; "
                f"{hazard.limits.rule} asks for the least distance to its taps "
                "where a source can't be butted"
            )
        out.append(finding)
    return out


def held(measured: Sequence[Source]) -> int:
    """How many devices of the block the check holds, of those that
    `sources` measured."""
    return len({s.device for s in measured})
