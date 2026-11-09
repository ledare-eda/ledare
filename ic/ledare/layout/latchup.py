"""The junctions that a block states its circuit may forward-bias
(`ForwardBiased`, ic/ledare/schematic/intents.py), as its layout draws them:
GF180MCU's 14.3 asks that "those diffusions must be marked by the
"Latchup_MK" layer with zero overlap to that diffusion and follow the I/O
latchup rules", whose IO.1 (a1) and IO.3 (a1) surround the diffusion by
its region's own taps.

`Layout.finish` draws the PDK's marker (`LayoutRules.latchup_mark`, none on
a PDK without one) over each run of diffusion that holds a stated device's
fingers, every diffusion shape that joins it, so that the marker coincides
with the COMP polygon (`marks`), and refuses a stated device whose row no
guard ring surrounds (`unringed`). Where the PDK gives a second ring's
figures (`LayoutRules.second_ring`, GF180MCU's IO.1 to IO.4), it refuses
one whose ring no second ring of the other region's taps surrounds, and
holds the finished cell to them (`second_rings`): the second ring's
width and contacts and its space from the marked diffusion; and the tap
distance of the other polarity's diffusion near a marked one, on the
assembled cell, its children's markers among them (`near_taps`). The layout draws by
the statement, never by a simulation; the voltage check holds the
statement to the simulations (ic/ledare/signoff/voltages/voltages.py).
"""

from __future__ import annotations

from collections.abc import Collection, Iterable, Mapping, Sequence

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import fingers
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect, union_area
from ic.ledare.layout.rows.declarations import Transistors
from ic.ledare.layout.rows.native import NativeRing, NativeRow, NativeRows
from ic.ledare.layout.taps import taps
from ic.ledare.pdk import pdk_pb2


def marks(
    shapes: Iterable[Shape],
    mosfets: Mapping[str, circuit_pb2.Mosfet],
    stated: Collection[str],
    layer: str,
) -> list[Shape]:
    """The marker on `layer` over the runs of diffusion, among a cell's own
    `shapes`, that hold the channels of the `stated` devices of `mosfets`:
    each diffusion shape that joins such a run, so that the markers'
    union is the run's, at zero overlap."""
    shapes = list(shapes)
    regions = [s.rect for s in shapes if s.layer == "diff"]
    channels = [c for d, c in fingers.channels(shapes, mosfets) if d in stated]
    marked: set[Rect] = set()
    frontier = [r for r in regions if any(_meets(r, c) for c in channels)]
    while frontier:
        rect = frontier.pop()
        if rect in marked:
            continue
        marked.add(rect)
        frontier += [r for r in regions if r not in marked and _meets(r, rect)]
    return [Shape(layer, r) for r in sorted(marked, key=lambda r: (r.y0, r.x0))]


def unringed(native: NativeRows | None, stated: Collection[str]) -> list[str]:
    """Why the rows don't surround each `stated` device by a guard ring of
    its region's taps, as GF180MCU's IO.1 (a1) and IO.3 (a1) ask of a
    diffusion that a circuit may forward-bias: a row that holds it, each of
    them where its fingers span several, stands in no ring (`ring`), or no
    row of the rows draws it."""
    problems: list[str] = []
    ringed = {name for r in (native.rings if native else ()) for name in r.rows}
    for device in sorted(stated):
        rows = _rows_of(native, device)
        if not rows:
            problems.append(
                f"{device} is stated forward-biased (ForwardBiased), but no row "
                "draws it, which a guard ring could surround: draw it in a "
                "row(...) within a ring(...)"
            )
        for row in rows:
            if row.declaration.name not in ringed:
                problems.append(
                    f"{device} is stated forward-biased (ForwardBiased), and its "
                    f"row {row.declaration.name!r} stands in no guard ring, which "
                    "GF180MCU's I/O latch-up rules ask of a forward-biased "
                    "diffusion (IO.1 a1, IO.3 a1): state ring(...) around it"
                )
    return problems


def second_rings(
    shapes: Collection[Shape],
    native: NativeRows | None,
    mosfets: Mapping[str, circuit_pb2.Mosfet],
    stated: Collection[str],
    figures: pdk_pb2.SecondRing,
) -> list[str]:
    """What of the PDK's second ring `figures` the cell's own `shapes` fall
    short of around each `stated` device, in each row that holds it whose
    ring surrounds it (`unringed` holds the rest): that ring stands in a
    second ring, of the other region's taps (`NativeRing.around`, IO.1 a2
    and IO.3 a2), each of whose sides is at least `width_nm` wide and
    whose contacts are more than `contact_ratio` of its tap's area (IO.2,
    IO.4), each measured once however many rows it surrounds; and the
    device's marked runs in the row are at most `space_nm` from that
    second ring on each side. The tap distance near the marked diffusion is
    the assembled cell's (`near_taps`)."""
    if native is None:
        return []
    rows = {r.declaration.name: r for r in native.rows}
    problems: list[str] = []
    held: set[str] = set()
    for device in sorted(stated):
        marked = [m.rect for m in marks(shapes, mosfets, {device}, "")]
        for row in _rows_of(native, device):
            name = row.declaration.name
            inner = next(
                (r for r in native.rings if not r.around and name in r.rows), None
            )
            if inner is None:
                continue
            outer = next((r for r in native.rings if r.around == inner.name), None)
            if outer is None:
                problems.append(
                    f"{device} is stated forward-biased (ForwardBiased), and the "
                    f"ring {inner.name!r} around its row {name!r} stands in no "
                    "second ring of the other region's taps, which "
                    f"{figures.source} ask around it: state ring(tap(...), "
                    "*ring(...), tap(...), name=...) around it"
                )
                continue
            bound = Rect.bounding(
                [*outer.columns, *(rows[n].active for n in outer.taps)]
            )
            drawn = [
                s.rect
                for s in shapes
                if s.layer == "tap" and s.net == outer.net and s.rect.overlaps(bound)
            ]
            sides = _sides(drawn, bound)
            if outer.name not in held:
                held.add(outer.name)
                problems += _width_and_contacts(shapes, outer, drawn, sides, figures)
            own = [m for m in marked if m.overlaps(row.active)]
            if not own:
                continue
            hole = Rect(
                bound.x0 + sides[0],
                bound.y0 + sides[2],
                bound.x1 - sides[1],
                bound.y1 - sides[3],
            )
            extent = Rect.bounding(own)
            space = max(
                extent.x0 - hole.x0,
                hole.x1 - extent.x1,
                extent.y0 - hole.y0,
                hole.y1 - extent.y1,
            )
            if space > figures.space_nm:
                problems.append(
                    f"{device}'s marked diffusion in row {name!r} stands "
                    f"{_um(space)} um from its second ring {outer.name!r} on a "
                    f"side, where {figures.source} ask at most "
                    f"{_um(figures.space_nm)} um: bring the ring nearer, or the "
                    "device to its edge"
                )
    return problems


def near_taps(
    shapes: Sequence[Shape], layer: str, figures: pdk_pb2.SecondRing
) -> list[str]:
    """What of the near figures of `figures` the assembled cell's `shapes`,
    flat, its children's among them (as `Layout.finish` reads a cell
    whole), fall short of: of each run of diffusion that the PDK's marker
    `layer` marks, whoever drew it, an NMOS's outside n-wells or a PMOS's in
    one, each run of the other polarity's diffusion within the near
    figure's reach of it, PMOS in an n-well near NMOS (IO.1 b), NMOS outside
    n-wells near PMOS (IO.3 b), at its furthest point within its distance
    of its region's taps' contacts, as the tap distance measures
    (layout/taps/taps.py), around n-wells."""
    marked = [s.rect for s in shapes if s.layer == layer]
    if not marked:
        return []
    distances = taps.Distances(taps.Drawing.of(shapes))
    diffusion = [s for s in shapes if s.layer == "diff"]
    problems: list[str] = []
    found: set[tuple[Rect, ...]] = set()
    for nmos in (True, False):
        near = figures.near_nmos if nmos else figures.near_pmos
        sources = [m for m in marked if distances.in_well(m) != nmos]
        if not near.distance_nm or not sources:
            continue
        for run in _runs([s.rect for s in diffusion]):
            key = tuple(run)
            if (
                key in found
                or distances.in_well(run[0]) != nmos
                or not any(
                    p.distance(m) <= near.within_nm for p in run for m in sources
                )
            ):
                continue
            furthest = max(distances.furthest(piece).distance for piece in run)
            if furthest <= near.distance_nm:
                continue
            found.add(key)
            nets = sorted({s.net for s in diffusion if s.rect in run and s.net})
            region = "n-well's" if nmos else "substrate's"
            bound = Rect.bounding(run)
            problems.append(
                f"the diffusion on {', '.join(nets) or 'no net'} from "
                f"({_um(bound.x0)}, {_um(bound.y0)}) to "
                f"({_um(bound.x1)}, {_um(bound.y1)}) um, within "
                f"{_um(near.within_nm)} um of a marked "
                f"{'NMOS' if nmos else 'PMOS'}'s diffusion, is {_um(furthest)} um "
                f"at its furthest point from the contacts of its {region} nearest "
                f"tap, where {figures.source} ask at most "
                f"{_um(near.distance_nm)} um: draw its row between two tap rows "
                f"of its {region} taps, a tap on each side of its fingers, or "
                "its fingers narrower"
            )
    return problems


def _rows_of(native: NativeRows | None, device: str) -> list[NativeRow]:
    """The rows of `native` that hold `device`'s fingers, top down."""
    return [
        r
        for r in (native.rows if native else ())
        if isinstance(r.declaration, Transistors)
        and device in (*r.declaration.left, *(r.declaration.right or ()))
    ]


def _width_and_contacts(
    shapes: Collection[Shape],
    ring: NativeRing,
    drawn: Sequence[Rect],
    sides: tuple[int, int, int, int],
    figures: pdk_pb2.SecondRing,
) -> list[str]:
    """What a second ring, `ring`, its tap `drawn` with `sides` wide (left,
    right, bottom, top), falls short of `figures`' width and contacts."""
    problems: list[str] = []
    narrowest = min(sides)
    if narrowest < figures.width_nm:
        problems.append(
            f"second ring {ring.name!r} on {ring.net} is {_um(narrowest)} um wide "
            f"on a side, where {figures.source} ask {_um(figures.width_nm)} um at "
            "least: leave its taps' width to the rows, which draw it so"
        )
    area = union_area(drawn)
    contacts = sum(
        s.rect.area
        for s in shapes
        if s.layer == "contact" and any(t.contains(s.rect) for t in drawn)
    )
    if area and contacts / area <= figures.contact_ratio:
        problems.append(
            f"second ring {ring.name!r} on {ring.net}: its contacts are "
            f"{100 * contacts / area:.1f} % of its tap's area, where "
            f"{figures.source} ask more than {100 * figures.contact_ratio:g} %"
        )
    return problems


def _sides(drawn: Sequence[Rect], bound: Rect) -> tuple[int, int, int, int]:
    """How wide the tap `drawn` is on each side of a ring whose bound is
    `bound`, left, right, bottom and top: the widest strip along that edge
    of the bound that it covers whole."""

    def covered(strip: Rect) -> bool:
        pieces = [
            Rect(
                max(r.x0, strip.x0),
                max(r.y0, strip.y0),
                min(r.x1, strip.x1),
                min(r.y1, strip.y1),
            )
            for r in drawn
            if r.overlaps(strip)
        ]
        return union_area(pieces) == strip.area

    xs = sorted({x for r in drawn for x in (r.x0, r.x1)})
    ys = sorted({y for r in drawn for y in (r.y0, r.y1)})
    left = max(
        (
            x - bound.x0
            for x in xs
            if x > bound.x0 and covered(Rect(bound.x0, bound.y0, x, bound.y1))
        ),
        default=0,
    )
    right = max(
        (
            bound.x1 - x
            for x in xs
            if x < bound.x1 and covered(Rect(x, bound.y0, bound.x1, bound.y1))
        ),
        default=0,
    )
    bottom = max(
        (
            y - bound.y0
            for y in ys
            if y > bound.y0 and covered(Rect(bound.x0, bound.y0, bound.x1, y))
        ),
        default=0,
    )
    top = max(
        (
            bound.y1 - y
            for y in ys
            if y < bound.y1 and covered(Rect(bound.x0, y, bound.x1, bound.y1))
        ),
        default=0,
    )
    return left, right, bottom, top


def _runs(regions: Sequence[Rect]) -> list[list[Rect]]:
    """`regions` of diffusion joined into runs, each of the shapes that
    meet (`_meets`), from the bottom left."""
    left = sorted(set(regions), key=lambda r: (r.y0, r.x0))
    runs: list[list[Rect]] = []
    while left:
        run = [left.pop(0)]
        grown = True
        while grown:
            grown = False
            for r in list(left):
                if any(_meets(r, p) for p in run):
                    run.append(r)
                    left.remove(r)
                    grown = True
        runs.append(run)
    return runs


def _um(nm: float) -> str:
    return f"{nm / 1000:g}"


def _meets(a: Rect, b: Rect) -> bool:
    """Whether `a` and `b` overlap or touch along an edge."""
    return (
        a.x0 <= b.x1
        and b.x0 <= a.x1
        and a.y0 <= b.y1
        and b.y0 <= a.y1
        and (min(a.x1, b.x1) > max(a.x0, b.x0) or min(a.y1, b.y1) > max(a.y0, b.y0))
    )
