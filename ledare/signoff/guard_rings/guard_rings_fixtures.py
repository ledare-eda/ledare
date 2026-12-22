# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The guard rings' fixtures (fixture_files.py): cells whose rows the rows
draw with rings (a rail's `ring`) on both PDKs, and cells made of them, as
guard_rings_test drew them before the check's Python was deleted.

`_drawn` places MP's row in a ring of the well's taps above MN's in one of
the substrate's, named by their top rails, `pring` and `nring`, unrouted.
Each case is on both PDKs but where it says:

- `up`, `down`: the rings as the rows draw them, turned up or down, of one
  row of contacts; `up_taken`, `down_taken`, with another net's metal, y's,
  in the room beside each side's metal (`_taken`); `up_short`,
  `down_short`, a contact taken out of the middle of each side of each ring
  (`_short`);
- `flat180`, `flatmirror`: `up` as a subcell, `first`, that its placer's
  drawing flattened, turned 180 or mirrored, moved; `flat180_short`,
  `flatmirror_short`, the same of `up` short of a contact in its n-ring's
  left column;
- `gap`: MN's ring's top tap 2 um above MN's row, which leaves room beside
  it; `room`, the same (sky130A); `feed`, the same with an m1 feed on vss
  over the rail, three times as long as the ring is wide, and y's metal
  beside its ends beyond the ring;
- `rows2`, `rows4`: rings of two and four rows of contacts, with their
  `_taken` and `_short`; `jogged`, `rows4`'s n-ring's top rail as two
  sections at different heights joined by a jog; `jogged_gone`, the same
  with its right half off its tap;
- `rows4_16`: MN and MP of 16 fingers in rings of four rows of contacts;
  `long`, its n-ring's top rail as three sections, the middle one spanning
  both heights; `widening`, its rail with a square widening in its middle;
- `without_contact`, `without_m1`: `up` with a contact taken out of the
  middle of its n-ring's left column, or the lowest m1 of its right one;
- `placed_vssa`, `placed_vss` (gf180mcuD): `gap`'s rows in a parent that
  places a child, X1, its vss joined to the parent's vssa or vss, whose m1
  on its own vss stands in the room below MN's ring's top tap;
- `ringless` (gf180mcuD): `up`'s shapes, no ring recorded;
- `deep` (gf180mcuD): `up` placing a chain of 1,100 cells, each the next,
  an m2 shape at its bottom;
- `wide_top` (gf180mcuD): `up` with its first ring's top wider than 64 bits,
  its ends within them;
- `negative_pitch` (gf180mcuD): a ring whose top holds contacts in a region
  1 nm wide at 2^63 - 201, on gf180mcuD's descriptor with contacts 1,000 nm
  square 1,001 nm apart less, on a grid of 1 nm.

Their reports are written by the tests' rules, gf180mcuD's 14.3.4 items 4
and 5 (`RULES`), on both PDKs, as guard_rings_test held both to them; but
`gap`'s, by each PDK's own answer.
"""

from __future__ import annotations

import dataclasses

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, subcells
from ledare.layout.cell import Cell, GuardRingStatement, Shape
from ledare.layout.geometry import Rect, Transform
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Block, Netlist, ground, inout, supply
from ledare.signoff import fixture_files, placed_rows
from ledare.signoff.fixture_files import Fixture

# The tests' rules: gf180mcuD's answer, by 14.3.4 items 4 and 5.
RULES = signoff_lib.answers(pdk_testing.load("gf180mcuD")).guard_rings


def _block(pdk: pdk_lib.Pdk, fingers: int = 2) -> Block:
    """An NMOS, MN, from y to vss, and a PMOS, MP, from y to vdd, each of
    `fingers` fingers 1 um wide, gated by a."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "MN",
        core.nmos(w=1000 * fingers, l=core.min_length_nm, fingers=fingers),
        d="y",
        g="a",
        s="vss",
        b="vss",
    )
    netlist.add(
        "MP",
        core.pmos(w=1000 * fingers, l=core.min_length_nm, fingers=fingers),
        d="y",
        g="a",
        s="vdd",
        b="vdd",
    )
    return netlist.build(
        f"guarded_{fingers}", [inout("y"), inout("a"), supply("vdd"), ground("vss")]
    )


def _child(pdk: pdk_lib.Pdk) -> Block:
    """A block of one NMOS, from y to its own vss, gated by a."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "M1",
        core.nmos(w=1000, l=core.min_length_nm),
        d="y",
        g="a",
        s="vss",
        b="vss",
    )
    return netlist.build("guard_child", [inout("y"), inout("a"), ground("vss")])


def _parent(pdk: pdk_lib.Pdk, child: Block, vss: str) -> Block:
    """`_block`'s devices, and `child` placed as X1, its vss joined to the
    parent's `vss`, which is the parent's ground or vssa, another port."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "MN",
        core.nmos(w=2000, l=core.min_length_nm, fingers=2),
        d="y",
        g="a",
        s="vss",
        b="vss",
    )
    netlist.add(
        "MP",
        core.pmos(w=2000, l=core.min_length_nm, fingers=2),
        d="y",
        g="a",
        s="vdd",
        b="vdd",
    )
    netlist.add("X1", child, y="cy", a="ca", vss=vss)
    ports = [inout("y"), inout("a"), inout("cy"), inout("ca")]
    if vss != "vss":
        ports.append(inout(vss))
    return netlist.build(
        f"guarded_parent_{vss}", [*ports, supply("vdd"), ground("vss")]
    )


def _drawn(
    pdk: pdk_lib.Pdk,
    up: bool = True,
    gap: int = 0,
    contact_rows: int = 1,
    block: Block | None = None,
) -> tuple[Block, Cell]:
    """MP's row in a ring of the well's taps above MN's in one of the
    substrate's, turned `up` or the other way, MN's ring's top tap `gap`
    above MN's row, every other gap then none, or each as near as the
    rules let it, the rings' taps of `contact_rows` rows of contacts, in
    `block`, or `_block`'s; placed from a diagram of rows alone, unrouted,
    its rings and tap rows recorded as `finish` records them."""
    block = block or _block(pdk)
    p_sd, n_sd = ("up", "down") if up else ("down", "up")
    taps = f"contact_rows = {contact_rows}"
    # With a gap, every other gap is pinned to none, as Python's place_rows
    # pinned them all where it was given any.
    apart = (
        ("pring", "p", 0),
        ("p", "well", 0),
        ("well", "nring", 0),
        ("nring", "n", gap),
        ("n", "bottom", 0),
    )
    # Each ring named by its top rail, as a diagram names it.
    placed = placed_rows.rows(
        block,
        "guarded.stk",
        pdk,
        placed_rows.frame_of(
            f'pring := rail(net("vdd"), {taps})',
            f'p := row("MP", sd = "{p_sd}")',
            f'well := rail(net("vdd"), {taps}, ring = pring)',
            f'nring := rail(net("vss"), {taps})',
            f'n := row("MN", sd = "{n_sd}")',
            f'bottom := rail(net("vss"), {taps}, ring = nring)',
            statements=[f"exact_gap({a}, {b}, {g})" for a, b, g in apart]
            if gap
            else [],
        ),
    )
    placed.cell.guard_rings = placed.guard_rings
    placed.cell.tap_rows = placed.tap_rows
    placed.cell.freeze()
    return block, placed.cell


def _nring(cell: Cell) -> GuardRingStatement:
    (nring,) = [r for r in cell.guard_rings if r.name == "nring"]
    return nring


def _without(cell: Cell, layer: str, side: str) -> Cell:
    """`cell`, with one shape of `layer` taken out of the n-ring's `side`
    column, its middle's, or its lowest piece's."""
    column = _nring(cell).sides()[side]
    within = sorted(
        (
            s
            for s in cell.shapes
            if s.layer == layer
            and s.net == "vss"
            and column.x0 <= s.rect.cx <= column.x1
            and column.y0 < s.rect.cy < column.y1
        ),
        key=lambda s: s.rect.cy,
    )
    gone = within[len(within) // 2] if layer == "contact" else within[0]
    cut = Cell(cell.name)
    cut.shapes = [s for s in cell.shapes if s is not gone]
    cut.guard_rings = list(cell.guard_rings)
    cut.freeze()
    return cut


def _short(cell: Cell) -> Cell:
    """`cell`, with the middle contact on its ring's net taken out of each
    side of each ring, by where it stands along the side: of a tap row,
    across its middle, of a column, between the tap rows."""
    gone: list[Shape] = []
    for ring in cell.guard_rings:
        for side, tap in ring.sides().items():
            row = side in ("top", "bottom")
            within = sorted(
                (
                    s
                    for s in cell.shapes
                    if s.layer == "contact"
                    and s.net == ring.net
                    and tap.x0 <= s.rect.cx <= tap.x1
                    and tap.y0 <= s.rect.cy <= tap.y1
                    and (row or tap.y0 < s.rect.cy < tap.y1)
                ),
                key=lambda s: (s.rect.cx, s.rect.cy) if row else (s.rect.cy, s.rect.cx),
            )
            gone.append(within[len(within) // 2])
    short = Cell(cell.name)
    short.shapes = [s for s in cell.shapes if all(s is not g for g in gone)]
    short.guard_rings = list(cell.guard_rings)
    short.freeze()
    return short


def _bands(tap: Rect, horizontal: bool, own: list[Rect]) -> list[Rect]:
    """A ring side's metal, its bands along it, as the crate's `metal` finds
    them with no footprint: the span of `tap` sliced into stretches of the
    ring's net's m1, `own`, clipped to the span, each with its band, the
    union across of the metal that covers the stretch whole, the widest of
    them that overlaps the tap, the first of the widest; a run of stretches
    of one band one band. guard_rings_fixtures_test holds them to the
    crate's."""

    def along(r: Rect) -> tuple[int, int]:
        return (r.x0, r.x1) if horizontal else (r.y0, r.y1)

    def across(r: Rect) -> tuple[int, int]:
        return (r.y0, r.y1) if horizontal else (r.x0, r.x1)

    start, end = along(tap)
    low, high = across(tap)
    clipped = [
        (max(a, start), min(b, end), across(r))
        for r in own
        for a, b in [along(r)]
        if a < end and start < b
    ]
    stops = sorted({start, end, *(e for a, b, _ in clipped for e in (a, b))})
    runs: list[tuple[int, int, tuple[int, int]]] = []
    for a, b in zip(stops, stops[1:], strict=False):
        merged: list[list[int]] = []
        for lo, hi in sorted(c for s, e, c in clipped if s <= a and b <= e):
            if merged and lo <= merged[-1][1]:
                merged[-1][1] = max(merged[-1][1], hi)
            else:
                merged.append([lo, hi])
        widest: tuple[int, int] | None = None
        for lo, hi in merged:
            if (
                lo < high
                and low < hi
                and (widest is None or hi - lo > widest[1] - widest[0])
            ):
                widest = (lo, hi)
        if widest is None:
            raise ValueError(f"no m1 over the tap at {a}..{b}")
        if runs and runs[-1][2] == widest and runs[-1][1] == a:
            runs[-1] = (runs[-1][0], b, widest)
        else:
            runs.append((a, b, widest))
    return [
        Rect(a, lo, b, hi) if horizontal else Rect(lo, a, hi, b)
        for a, b, (lo, hi) in runs
    ]


def _taken(cell: Cell, tech: Tech, package_net: str = "y") -> Cell:
    """`cell`, with m1 of another net, `package_net`, over the strip beside
    each side's metal where the check finds room to widen it, so that no
    room is left."""
    taken = Cell(cell.name)
    taken.shapes = list(cell.shapes)
    width = tech.width("m1")
    for placed in cell.guard_rings:
        own = [s.rect for s in cell.shapes if s.layer == "m1" and s.net == placed.net]
        for side, side_tap in placed.sides().items():
            for band in _bands(side_tap, side in ("top", "bottom"), own):
                if side in ("top", "bottom"):
                    strips = (
                        Rect(band.x0, band.y1, band.x1, band.y1 + width),
                        Rect(band.x0, band.y0 - width, band.x1, band.y0),
                    )
                else:
                    strips = (
                        Rect(band.x1, band.y0, band.x1 + width, band.y1),
                        Rect(band.x0 - width, band.y0, band.x0, band.y1),
                    )
                taken.shapes.extend(Shape("m1", strip, package_net) for strip in strips)
    taken.guard_rings = list(cell.guard_rings)
    taken.freeze()
    return taken


# The orientations under which a subcell is flattened into its placer's
# cell: turned 180, and mirrored, each moved.
_TURNS = {
    "flat180": Transform(40000, 30000, 180, False),
    "flatmirror": Transform(40000, 30000, 0, True),
}


def _flattened(block: Block, cell: Cell, turn: Transform) -> Cell:
    """`cell`, of `block`, as a subcell `first` of a cell of `block` that
    places it by `turn` and flattens it, as a placer's `finish` does last
    (layout/subcells.py), finished."""
    cell.subcell = True
    top = Cell(cell.name)
    top.place("first", cell).transform = turn
    subcells.flatten(top, block.module)
    top.freeze()
    return top


def _rules(pdk: pdk_lib.Pdk) -> signoff_pb2.HazardAnswers:
    """`pdk`'s catalogue of answers, its guard rings' the tests' `RULES`."""
    answers = signoff_pb2.HazardAnswers()
    answers.CopyFrom(signoff_lib.answers(pdk))
    answers.guard_rings.CopyFrom(RULES)
    return answers


def _of(cell: Cell, block: Block, pdk: pdk_lib.Pdk) -> Fixture:
    """`cell` of `block` on `pdk`, its report by the tests' rules."""
    return Fixture(cell.library(pdk.name), block.package, pdk, _rules(pdk))


def _rows(
    pdk: pdk_lib.Pdk, up: bool, gap: int, contact_rows: int, fingers: int
) -> tuple[Block, Cell]:
    """`_drawn`'s rows, turned `up`, `gap` above MN's row, of `contact_rows`
    rows of contacts, of `_block`'s devices of `fingers` fingers."""
    return _drawn(pdk, up, gap, contact_rows, _block(pdk, fingers))


def _case(
    up: bool = True, gap: int = 0, contact_rows: int = 1, fingers: int = 2
) -> fixture_files.Case:
    """The rows that `_rows` draws, as drawn."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        block, cell = _rows(pdk, up, gap, contact_rows, fingers)
        return _of(cell, block, pdk)

    return case


def _changed(change: str, up: bool = True, contact_rows: int = 1) -> fixture_files.Case:
    """The rows that `_rows` draws, of 2 fingers, then `change`d: `taken`,
    `short`, `without_contact` or `without_m1`."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        block, cell = _rows(pdk, up, 0, contact_rows, 2)
        if change == "taken":
            cell = _taken(cell, Tech(pdk))
        elif change == "short":
            cell = _short(cell)
        elif change == "without_contact":
            cell = _without(cell, "contact", "left")
        else:
            cell = _without(cell, "m1", "right")
        return _of(cell, block, pdk)

    return case


def _flat(turn: str, short: bool = False) -> fixture_files.Case:
    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        block, cell = _drawn(pdk)
        if short:
            cell = _without(cell, "contact", "left")
        return _of(_flattened(block, cell, _TURNS[turn]), block, pdk)

    return case


def _gap(name: str) -> Fixture:
    """`gap`, its report by the PDK's own answer."""
    pdk = pdk_testing.load(name)
    block, cell = _drawn(pdk, gap=2000)
    return Fixture(cell.library(pdk.name), block.package, pdk)


def _feed(name: str) -> Fixture:
    """MN's ring's top tap 2 um above MN's row, beside whose rail the cell
    leaves room within the ring, and an m1 feed on vss over the rail, three
    times as long as the ring is wide, with another net's metal beside its
    ends beyond the ring."""
    pdk = pdk_testing.load(name)
    tech = Tech(pdk)
    block, drawn = _drawn(pdk, gap=2000)
    top = _nring(drawn).top
    rail = max(
        (
            s.rect
            for s in drawn.shapes
            if s.layer == "m1" and s.net == "vss" and s.rect.overlaps(top)
        ),
        key=lambda r: r.width,
    )
    reach = top.width
    feed = Rect(top.x0 - reach, rail.y0, top.x1 + reach, rail.y1)
    width, space = tech.width("m1"), tech.layer("m1").min_space_nm
    beyond = [
        Rect(x0, y0, x1, y0 + width)
        for x0, x1 in (
            (feed.x0, top.x0 - 3 * space),
            (top.x1 + 3 * space, feed.x1),
        )
        for y0 in (feed.y1, feed.y0 - width)
    ]
    cell = Cell(drawn.name)
    cell.shapes = [
        *drawn.shapes,
        Shape("m1", feed, "vss"),
        *(Shape("m1", r, "y") for r in beyond),
    ]
    cell.guard_rings = list(drawn.guard_rings)
    cell.freeze()
    return _of(cell, block, pdk)


def _over(drawn: Cell) -> tuple[list[Shape], Rect]:
    """The m1 on vss over the n-ring's top tap that runs across its middle,
    and the rail that they make."""
    top = _nring(drawn).top
    over = [
        s
        for s in drawn.shapes
        if s.layer == "m1"
        and s.net == "vss"
        and s.rect.overlaps(top)
        and s.rect.x0 < top.cx < s.rect.x1
    ]
    return over, Rect.bounding(s.rect for s in over)


def _jogged(gone: bool) -> fixture_files.Case:
    """MN's ring's top rail, of taps of four rows of contacts, as two
    sections at different heights, each m1's least width, the left one low
    and the right one high, joined by a jog in the middle and by the columns
    at their ends, closed; or, `gone`, its right half's metal off its tap,
    closed above it."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        tech = Tech(pdk)
        block, drawn = _drawn(pdk, contact_rows=4)
        top = _nring(drawn).top
        over, rail = _over(drawn)
        w = tech.width("m1")
        mid = tech.snap_down(top.cx)
        if gone:
            above = Rect(mid - w, top.y1 + w, rail.x1, top.y1 + 2 * w)
            metal = [
                Rect(rail.x0, rail.y0, mid + w, rail.y1),
                Rect(mid - w, rail.y0, mid + w, above.y1),
                above,
            ]
        else:
            metal = [
                Rect(rail.x0, rail.y0, mid + w, rail.y0 + w),
                Rect(mid - w, rail.y1 - w, rail.x1, rail.y1),
                Rect(mid - w, rail.y0, mid + w, rail.y1),
            ]
        cell = Cell(drawn.name)
        cell.shapes = [s for s in drawn.shapes if s not in over] + [
            Shape("m1", r, "vss") for r in metal
        ]
        cell.guard_rings = list(drawn.guard_rings)
        cell.freeze()
        return _of(cell, block, pdk)

    return case


def _long(name: str) -> Fixture:
    """MN's ring, around 16 fingers, its top rail, of taps of four rows of
    contacts, as three sections, closed: a low one at its left, a high one
    at its right, each m1's least width, and between them one along half
    the tap that spans both heights; other nets' metal beside the low and
    high sections' far ends, by the columns, both ways."""
    pdk = pdk_testing.load(name)
    tech = Tech(pdk)
    block, drawn = _drawn(pdk, contact_rows=4, block=_block(pdk, 16))
    nring = _nring(drawn)
    top = nring.top
    over, rail = _over(drawn)
    w = tech.width("m1")
    a = tech.snap_down(top.x0 + top.width // 4)
    b = tech.snap_up(top.x1 - top.width // 4)
    low, high = rail.y0 + w, rail.y1 - w
    sections = [
        Rect(rail.x0, rail.y0, a, low),
        Rect(a, rail.y0, b, rail.y1),
        Rect(b, high, rail.x1, rail.y1),
    ]
    ends = (nring.left.x1, nring.right.x0 - w)
    blockers = [
        Rect(ends[0], rail.y0 - w, ends[0] + w, rail.y0),
        Rect(ends[0], low, ends[0] + w, low + w),
        Rect(ends[1], high - w, ends[1] + w, high),
        Rect(ends[1], rail.y1, ends[1] + w, rail.y1 + w),
    ]
    cell = Cell(drawn.name)
    cell.shapes = [
        *(s for s in drawn.shapes if s not in over),
        *(Shape("m1", r, "vss") for r in sections),
        *(Shape("m1", r, "y") for r in blockers),
    ]
    cell.guard_rings = list(drawn.guard_rings)
    cell.freeze()
    return _of(cell, block, pdk)


def _widening(name: str) -> Fixture:
    """MN's ring, around 16 fingers, its top rail, of taps of four rows of
    contacts, one continuous rail: m1's least width either side of a square
    widening in its middle three times as wide, closed; other nets' metal
    beside the narrow stretches' far ends; its tap rows recorded."""
    pdk = pdk_testing.load(name)
    tech = Tech(pdk)
    block, drawn = _drawn(pdk, contact_rows=4, block=_block(pdk, 16))
    nring = _nring(drawn)
    top = nring.top
    over, rail = _over(drawn)
    w = tech.width("m1")
    wide = 3 * w
    c = tech.snap_down(top.cx - wide // 2)
    y0 = rail.y0
    pieces = [
        Rect(rail.x0, y0, c, y0 + w),
        Rect(c, y0, c + wide, y0 + wide),
        Rect(c + wide, y0, rail.x1, y0 + w),
    ]
    ends = (nring.left.x1, nring.right.x0 - w)
    blockers = [Rect(x, y, x + w, y + w) for x in ends for y in (y0 - w, y0 + w)]
    cell = Cell(drawn.name)
    cell.shapes = [
        *(s for s in drawn.shapes if s not in over),
        *(Shape("m1", r, "vss") for r in pieces),
        *(Shape("m1", r, "y") for r in blockers),
    ]
    cell.guard_rings = list(drawn.guard_rings)
    cell.tap_rows = list(drawn.tap_rows)
    cell.freeze()
    return _of(cell, block, pdk)


def _placed(joined: str) -> fixture_files.Case:
    """`gap`'s rows in a parent that places X1, a child of one NMOS whose vss
    the parent joins to its own `joined`, and whose cell is m1 on its vss in
    the room below MN's ring's top tap, a contact's pitch down."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        tech = Tech(pdk)
        child = _child(pdk)
        parent = _parent(pdk, child, joined)
        _, drawn = _drawn(pdk, gap=2000, block=parent)
        cut = tech.cut("contact")
        pitch = cut.size_nm + cut.space_nm
        top = _nring(drawn).top
        cell = Cell(drawn.name)
        cell.shapes = list(drawn.shapes)
        cell.guard_rings = list(drawn.guard_rings)
        placed = Cell(child.name)
        placed.shapes = [
            Shape(
                "m1",
                Rect(top.cx - 300, top.y0 - pitch, top.cx + 300, top.y0 - pitch + 300),
                "vss",
            )
        ]
        placed.freeze()
        cell.place("X1", placed)
        cell.freeze()
        return _of(cell, parent, pdk)

    return case


def _ringless(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    block, drawn = _drawn(pdk)
    cell = Cell(drawn.name)
    cell.shapes = list(drawn.shapes)
    cell.freeze()
    return _of(cell, block, pdk)


def _deep(name: str) -> Fixture:
    """`up` placing a chain of 1,100 cells, each the next, each module the
    next's, an m2 shape at its bottom on vss."""
    pdk = pdk_testing.load(name)
    block, drawn = _drawn(pdk)
    library = drawn.library(pdk.name)
    package = circuit_pb2.Package()
    package.CopyFrom(block.package)
    parent, parent_module = library.cells[0], block.module.name
    for level in range(1100):
        child = library.cells.add(name=f"level{level}")
        child.geometry.SetInParent()
        parent.geometry.placements.add(name="x", cell=child.name)
        package.modules.add(name=child.name).netlist.SetInParent()
        placing = next(m for m in package.modules if m.name == parent_module)
        instance = placing.netlist.instances.add(name="x", module=child.name)
        instance.connections.add(port="vss", net="vss")
        parent, parent_module = child, child.name
    shape = parent.geometry.shapes.add(layer="m2", net="vss")
    shape.rect.CopyFrom(cell_pb2.Rect(x0=3, y0=3, x1=4, y1=4))
    return Fixture(library, package, pdk, _rules(pdk))


def _wide_top(name: str) -> Fixture:
    """`up` with its first ring's top from -2^62 - 100,000 to 2^62 +
    100,000: its ends within 64 bits, its width not."""
    pdk = pdk_testing.load(name)
    block, drawn = _drawn(pdk)
    library = drawn.library(pdk.name)
    top = library.cells[0].geometry.guard_rings[0].top
    top.x0 = -(1 << 62) - 100000
    top.x1 = (1 << 62) + 100000
    return Fixture(library, block.package, pdk, _rules(pdk))


def _negative_pitch(name: str) -> Fixture:
    """A cell of a tap on vss and a ring of it whose top holds contacts in a
    region 1 nm wide at 2^63 - 201, on `name`'s descriptor with contacts
    1,000 nm square 1,001 nm apart less, on a grid of 1 nm."""
    base = pdk_testing.load(name)
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(base.descriptor)
    descriptor.grid_nm = 1
    for cut in descriptor.layout.cuts:
        if cut.name == "contact":
            cut.size_nm, cut.space_nm, cut.array_space_nm = 1000, -1001, 0
    pdk = dataclasses.replace(base, descriptor=descriptor)
    enclosure = Tech(pdk).enclosure("tap", "contact")
    x0 = (1 << 63) - 201
    top = Rect(
        x0 - enclosure.ends,
        -enclosure.sides,
        x0 + 1 + enclosure.ends,
        1000 + enclosure.sides,
    )
    side = Rect(0, 0, 10, 10)
    cell = Cell("negative")
    cell.add("tap", side, "vss")
    cell.guard_rings = [
        GuardRingStatement("ring", "vss", False, (), top, side, side, side)
    ]
    cell.freeze()
    package = circuit_pb2.Package(top="negative")
    package.modules.add(name="negative").netlist.SetInParent()
    return Fixture(cell.library(pdk.name), package, pdk, _rules(pdk))


CASES: dict[str, fixture_files.Case] = {
    "up": _case(),
    "down": _case(up=False),
    "up_taken": _changed("taken"),
    "down_taken": _changed("taken", up=False),
    "up_short": _changed("short"),
    "down_short": _changed("short", up=False),
    "flat180": _flat("flat180"),
    "flatmirror": _flat("flatmirror"),
    "flat180_short": _flat("flat180", short=True),
    "flatmirror_short": _flat("flatmirror", short=True),
    "gap": _gap,
    "room": _case(gap=2000),
    "feed": _feed,
    "rows2": _case(contact_rows=2),
    "rows2_taken": _changed("taken", contact_rows=2),
    "rows2_short": _changed("short", contact_rows=2),
    "rows4": _case(contact_rows=4),
    "rows4_taken": _changed("taken", contact_rows=4),
    "rows4_short": _changed("short", contact_rows=4),
    "jogged": _jogged(gone=False),
    "jogged_gone": _jogged(gone=True),
    "rows4_16": _case(contact_rows=4, fingers=16),
    "long": _long,
    "widening": _widening,
    "without_contact": _changed("without_contact"),
    "without_m1": _changed("without_m1"),
    "placed_vssa": _placed("vssa"),
    "placed_vss": _placed("vss"),
    "ringless": _ringless,
    "deep": _deep,
    "wide_top": _wide_top,
    "negative_pitch": _negative_pitch,
}


if __name__ == "__main__":
    fixture_files.main(CASES)
