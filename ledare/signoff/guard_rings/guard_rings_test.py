"""Tests the guard rings' check of cells (guard_rings.py) whose rows the
rows draw with rings (a rail's `ring`) on both PDKs: a ring of the substrate's taps
around an NMOS row and one of a well's around a PMOS row, turned up and
down, which hold as many contacts as fit, their metal closed, with no room
beside them for another row of contacts, and whose metal the rows draw at
its least, beside which the cell leaves room, a finding of each side but
where another net's metal takes the room; a column's contact taken out, a
piece of a column's metal taken out, a gap within a ring wide enough for
another row of contacts, a rail jogged between two heights, one whose long
middle section spans both heights, the room beside it alone, and one off
its tap along part of its span, each a finding; a cell without a ring,
none; and the check's run by the PDK's answer. Each of the findings' tests
holds the Rust path that the sign-off program reads them through
(`_report.Cells`,
signoff/cells/rings.rs) to the Python's (`_alike`)."""

from __future__ import annotations

import contextlib
import io
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from ledare import exceptions_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, subcells
from ledare.layout import layout as layout_module
from ledare.layout.cell import Cell, GuardRingStatement, Shape, from_library
from ledare.layout.geometry import Rect, Transform
from ledare.layout.tech import Tech, TechError
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.pdk import signoff as signoff_lib
from ledare.schematic.schematic import Block, Netlist, ground, inout, supply
from ledare.signoff import _report, answers_reading, diagrams, measuring, report_pb2
from ledare.signoff.guard_rings import guard_rings

PDKS = ("gf180mcuD", "sky130A")
GF180 = pdk_lib.load("gf180mcuD")
RULES = signoff_lib.load(GF180).guard_rings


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
    rules let it, the rings' taps of
    `contact_rows` rows of contacts, in `block`, or `_block`'s; placed from
    a diagram of rows alone, unrouted, its rings and tap rows recorded as
    `finish` records them."""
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
    layout, native = diagrams.rows(
        block,
        "guarded.stk",
        pdk,
        diagrams.frame_of(
            f'pring := rail("vdd", {taps})',
            f'p := row("MP", sd = "{p_sd}")',
            f'well := rail("vdd", {taps}, ring = pring)',
            f'nring := rail("vss", {taps})',
            f'n := row("MN", sd = "{n_sd}")',
            f'bottom := rail("vss", {taps}, ring = nring)',
            statements=[f"exact_gap({a}, {b}, {g})" for a, b, g in apart]
            if gap
            else [],
        ),
    )
    layout.cell.guard_rings = layout_module._guard_rings(native)
    layout.cell.tap_rows = layout_module._tap_rows(layout.tech, native)
    layout.cell.freeze()
    return block, layout.cell


def _without(cell: Cell, layer: str, side: str) -> Cell:
    """`cell`, with one shape of `layer` taken out of the n-ring's `side`
    column, its middle's, or its lowest piece's."""
    (nring,) = [r for r in cell.guard_rings if r.name == "nring"]
    column = nring.sides()[side]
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
            bands = guard_rings.metal(side_tap, side in ("top", "bottom"), own)
            assert bands is not None
            for band in bands:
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
_TURNS = (Transform(40000, 30000, 180, False), Transform(40000, 30000, 0, True))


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


_python_findings = guard_rings.findings


def _alike(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    hazard: signoff_pb2.GuardRings,
) -> list[report_pb2.SignoffFinding]:
    """`guard_rings.findings`, held to the Rust path's, of the cells read
    of their message (`_report.Cells`): the same findings, or the same
    error, and the same rings held."""
    cells = _report.Cells(
        cell.library(tech.pdk.name).SerializeToString(),
        package.SerializeToString(),
        tech.pdk.descriptor.SerializeToString(),
        TechError,
    )
    if cells.guard_rings_held() != guard_rings.held(cell):
        raise AssertionError("the Rust path holds other rings")
    try:
        found = _python_findings(cell, package, tech, hazard)
    except Exception as error:
        try:
            cells.guard_rings(hazard.SerializeToString())
        except Exception as rust:
            if (type(rust), str(rust)) != (type(error), str(error)):
                raise AssertionError(f"{rust!r} where the Python raised {error!r}")
            raise
        raise AssertionError(f"the Rust path found where the Python raised {error!r}")
    rust = [
        report_pb2.SignoffFinding.FromString(f)
        for f in cells.guard_rings(hazard.SerializeToString())
    ]
    if rust != found:
        raise AssertionError(f"the Rust path found {rust} where the Python {found}")
    return found


def _widths(found: list) -> list[str]:
    return [f.item for f in found if f.item.endswith(" width")]


class FindingsTest(unittest.TestCase):
    def setUp(self) -> None:
        patched = mock.patch.object(guard_rings, "findings", _alike)
        patched.start()
        self.addCleanup(patched.stop)

    def test_a_flattened_subcells_rings_are_held_in_its_frame(self) -> None:
        """The rings of a subcell that the cell's drawing flattened, turned
        180 or mirrored, are held as in the subcell's own cell, in its
        frame, by its tap rows, each named by its path; and a contact
        missing from its ring's side falls short there too."""
        for name in PDKS:
            pdk = pdk_lib.load(name)
            tech = Tech(pdk)
            for turn in _TURNS:
                with self.subTest(name, turn=turn):
                    block, cell = _drawn(pdk)
                    own = guard_rings.findings(cell, block.package, tech, RULES)
                    top = _flattened(block, cell, turn)
                    found = guard_rings.findings(top, block.package, tech, RULES)
                    self.assertEqual(
                        [(f.item, f.context) for f in found],
                        [(f"first/{f.item}", f.context) for f in own],
                    )
                    self.assertEqual(guard_rings.held(top), 2)
                    block, cell = _drawn(pdk)
                    short = _without(cell, "contact", "left")
                    found = guard_rings.findings(
                        _flattened(block, short, turn), block.package, tech, RULES
                    )
                    self.assertIn("first/nring: left contacts", [f.item for f in found])

    def test_rings_as_the_rows_draw_them_fall_short_of_their_widths(self) -> None:
        """Of nothing but their metal's width, which the rows draw at its
        least beside the room that the stacking leaves; with another net's
        metal in that room, of nothing."""
        for name in PDKS:
            for up in (True, False):
                with self.subTest(name, up=up):
                    pdk = pdk_lib.load(name)
                    block, cell = _drawn(pdk, up)
                    tech = Tech(pdk)
                    self.assertEqual(guard_rings.held(cell), 2)
                    found = guard_rings.findings(cell, block.package, tech, RULES)
                    self.assertTrue(found)
                    self.assertEqual(_widths(found), [f.item for f in found])
                    for finding in found:
                        self.assertIn("m1's least width", finding.context)
                        self.assertIn("14.3.4 item 4", finding.context)
                    self.assertEqual(
                        guard_rings.findings(
                            _taken(cell, tech), block.package, tech, RULES
                        ),
                        [],
                    )
                    shapes = guard_rings.flat(cell, block.package)
                    for placed in cell.guard_rings:
                        counted = guard_rings.contacts(tech, placed, shapes)
                        self.assertEqual(
                            [side for side, _, _ in counted],
                            ["top", "bottom", "left", "right"],
                        )
                        for side, drawn, fit in counted:
                            self.assertEqual(drawn, fit, (placed.name, side))
                            self.assertGreater(fit, 0, (placed.name, side))
                        self.assertTrue(guard_rings.closed(placed, shapes))

    def test_a_feed_past_the_ring_hides_no_room_beside_its_rail(self) -> None:
        """MN's ring's top tap 2 um above MN's row, beside whose rail the
        cell leaves room within the ring, and an m1 feed on vss over the
        rail, three times as long as the ring is wide, with another net's
        metal beside its ends beyond the ring: the room beside the rail over
        the ring's top is still found."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                block, drawn = _drawn(pdk, gap=2000)
                self.assertIn(
                    "nring: top width",
                    [
                        f.item
                        for f in guard_rings.findings(drawn, block.package, tech, RULES)
                    ],
                )
                (nring,) = [r for r in drawn.guard_rings if r.name == "nring"]
                top = nring.top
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
                found = guard_rings.findings(cell, block.package, tech, RULES)
                self.assertIn("nring: top width", [f.item for f in found])

    def test_a_jogged_rail_s_sections_are_held(self) -> None:
        """MN's ring's top rail, of taps of four rows of contacts, as two
        sections at different heights, each m1's least width, the left one
        low and the right one high, joined by a jog in the middle and by
        the columns at their ends, closed, with room beside them within
        the tap: its sections and the jog are held, but the columns'
        footprints, a finding of the top's width; and a side with no m1 over its tap along part of its span, a
        finding that says so."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                block, drawn = _drawn(pdk, contact_rows=4)
                (nring,) = [r for r in drawn.guard_rings if r.name == "nring"]
                top = nring.top
                over = [
                    s
                    for s in drawn.shapes
                    if s.layer == "m1"
                    and s.net == "vss"
                    and s.rect.overlaps(top)
                    and s.rect.x0 < top.cx < s.rect.x1
                ]
                rail = Rect.bounding(s.rect for s in over)
                w = tech.width("m1")
                mid = tech.snap_down(top.cx)
                jogged = [
                    Rect(rail.x0, rail.y0, mid + w, rail.y0 + w),
                    Rect(mid - w, rail.y1 - w, rail.x1, rail.y1),
                    Rect(mid - w, rail.y0, mid + w, rail.y1),
                ]
                cell = Cell(drawn.name)
                cell.shapes = [s for s in drawn.shapes if s not in over] + [
                    Shape("m1", r, "vss") for r in jogged
                ]
                cell.guard_rings = list(drawn.guard_rings)
                cell.freeze()
                shapes = guard_rings.flat(cell, block.package)
                self.assertTrue(guard_rings.closed(nring, shapes))
                own = [s.rect for s in shapes if s.layer == "m1" and s.net == "vss"]
                bands = guard_rings.metal(
                    top, True, own, guard_rings.footprints(nring, "top", [])
                )
                assert bands is not None
                self.assertEqual(
                    [(b.y0, b.y1) for b in bands if b.width >= w],
                    [
                        (rail.y0, rail.y0 + w),
                        (rail.y0, rail.y1),
                        (rail.y1 - w, rail.y1),
                    ],
                )
                found = guard_rings.findings(cell, block.package, tech, RULES)
                (width,) = [f for f in found if f.item == "nring: top width"]
                self.assertIn("within its top side's m1", width.context)
                # Its right half's metal off its tap, closed above it.
                gone = Cell(drawn.name)
                above = Rect(mid - w, top.y1 + w, rail.x1, top.y1 + 2 * w)
                gone.shapes = [s for s in drawn.shapes if s not in over] + [
                    Shape("m1", r, "vss")
                    for r in (
                        Rect(rail.x0, rail.y0, mid + w, rail.y1),
                        Rect(mid - w, rail.y0, mid + w, above.y1),
                        above,
                    )
                ]
                gone.guard_rings = list(drawn.guard_rings)
                gone.freeze()
                shapes = guard_rings.flat(gone, block.package)
                own = [s.rect for s in shapes if s.layer == "m1" and s.net == "vss"]
                self.assertIsNone(guard_rings.metal(top, True, own))
                found = guard_rings.findings(gone, block.package, tech, RULES)
                (width,) = [f for f in found if f.item == "nring: top width"]
                self.assertIn("doesn't run over its tap", width.context)

    def test_a_long_section_across_both_heights_is_held(self) -> None:
        """MN's ring, around 16 fingers, its top rail, of taps of four rows
        of contacts, as three sections, closed: a low one at its left, a
        high one at its right, each m1's least width, and between them one
        along half the tap, longer than it is wide, that spans both
        heights; other nets' metal beside the low and high sections' far
        ends, which takes the room beside them: the middle section is no
        transition but a stretch of the rail, held, a finding of the top's
        width beside it."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                block, drawn = _drawn(pdk, contact_rows=4, block=_block(pdk, 16))
                (nring,) = [r for r in drawn.guard_rings if r.name == "nring"]
                top = nring.top
                over = [
                    s
                    for s in drawn.shapes
                    if s.layer == "m1"
                    and s.net == "vss"
                    and s.rect.overlaps(top)
                    and s.rect.x0 < top.cx < s.rect.x1
                ]
                rail = Rect.bounding(s.rect for s in over)
                w = tech.width("m1")
                a = tech.snap_down(top.x0 + top.width // 4)
                b = tech.snap_up(top.x1 - top.width // 4)
                self.assertGreater(b - a, rail.height)
                low, high = rail.y0 + w, rail.y1 - w
                self.assertLess(low, high)
                sections = [
                    Rect(rail.x0, rail.y0, a, low),
                    Rect(a, rail.y0, b, rail.y1),
                    Rect(b, high, rail.x1, rail.y1),
                ]
                # Beside the low and high sections' far ends, by the
                # columns, both ways.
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
                shapes = guard_rings.flat(cell, block.package)
                self.assertTrue(guard_rings.closed(nring, shapes))
                found = guard_rings.findings(cell, block.package, tech, RULES)
                self.assertIn("nring: top width", [f.item for f in found])
                own = [s.rect for s in shapes if s.layer == "m1" and s.net == "vss"]
                bands = guard_rings.metal(top, True, own)
                assert bands is not None
                self.assertIn(Rect(a, rail.y0, b, rail.y1), bands)

    def test_a_widening_of_the_rail_is_held(self) -> None:
        """MN's ring, around 16 fingers, its top rail, of taps of four rows
        of contacts, one continuous rail: m1's least width either side of a
        square widening in its middle three times as wide, as long as it is
        wide, closed; other nets' metal beside the narrow stretches' far
        ends, which takes the room beside them: the widening is a stretch of
        the rail, held for the room beside it, a finding of the top's
        width."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                block, drawn = _drawn(pdk, contact_rows=4, block=_block(pdk, 16))
                (nring,) = [r for r in drawn.guard_rings if r.name == "nring"]
                top = nring.top
                over = [
                    s
                    for s in drawn.shapes
                    if s.layer == "m1"
                    and s.net == "vss"
                    and s.rect.overlaps(top)
                    and s.rect.x0 < top.cx < s.rect.x1
                ]
                rail = Rect.bounding(s.rect for s in over)
                w = tech.width("m1")
                wide = 3 * w
                self.assertLessEqual(wide, rail.height)
                c = tech.snap_down(top.cx - wide // 2)
                y0 = rail.y0
                pieces = [
                    Rect(rail.x0, y0, c, y0 + w),
                    Rect(c, y0, c + wide, y0 + wide),
                    Rect(c + wide, y0, rail.x1, y0 + w),
                ]
                ends = (nring.left.x1, nring.right.x0 - w)
                blockers = [
                    Rect(x, y, x + w, y + w) for x in ends for y in (y0 - w, y0 + w)
                ]
                cell = Cell(drawn.name)
                cell.shapes = [
                    *(s for s in drawn.shapes if s not in over),
                    *(Shape("m1", r, "vss") for r in pieces),
                    *(Shape("m1", r, "y") for r in blockers),
                ]
                cell.guard_rings = list(drawn.guard_rings)
                cell.tap_rows = list(drawn.tap_rows)
                cell.freeze()
                shapes = guard_rings.flat(cell, block.package)
                self.assertTrue(guard_rings.closed(nring, shapes))
                found = guard_rings.findings(cell, block.package, tech, RULES)
                self.assertIn("nring: top width", [f.item for f in found])

    def test_rings_of_several_rows_of_contacts_fall_short_of_nothing(
        self,
    ) -> None:
        """Rings whose taps hold two and four rows of contacts, the latter
        an array's on gf180mcuD (CO.2b), as many as fit in each side."""
        for name in PDKS:
            for rows in (2, 4):
                with self.subTest(name, rows=rows):
                    pdk = pdk_lib.load(name)
                    block, cell = _drawn(pdk, contact_rows=rows)
                    tech = Tech(pdk)
                    shapes = guard_rings.flat(cell, block.package)
                    for placed in cell.guard_rings:
                        self.assertEqual(placed.contact_rows, rows)
                        for side, drawn, fit in guard_rings.contacts(
                            tech, placed, shapes
                        ):
                            self.assertEqual(drawn, fit, (placed.name, side))
                    self.assertEqual(
                        guard_rings.findings(
                            _taken(cell, tech), block.package, tech, RULES
                        ),
                        [],
                    )

    def test_a_placed_block_s_nets_are_the_parent_s(self) -> None:
        """A placed block's m1 on its own vss, in the room below MN's ring's
        top tap: joined to the parent's vssa, another net than the ring's,
        it leaves no room there; joined to the parent's vss, the ring's net,
        it is the ring's own metal, and the room is found."""
        for joined, room in (("vssa", False), ("vss", True)):
            with self.subTest(joined):
                pdk = GF180
                child = _child(pdk)
                parent = _parent(pdk, child, joined)
                _, drawn = _drawn(pdk, gap=2000, block=parent)
                (nring,) = [r for r in drawn.guard_rings if r.name == "nring"]
                pitch = sum(
                    (
                        Tech(pdk).cut("contact").size_nm,
                        Tech(pdk).cut("contact").space_nm,
                    )
                )
                top = nring.top
                cell = Cell(drawn.name)
                cell.shapes = list(drawn.shapes)
                cell.guard_rings = list(drawn.guard_rings)
                placed = Cell(child.name)
                placed.shapes = [
                    Shape(
                        "m1",
                        Rect(
                            top.cx - 300,
                            top.y0 - pitch,
                            top.cx + 300,
                            top.y0 - pitch + 300,
                        ),
                        "vss",
                    )
                ]
                placed.freeze()
                cell.place("X1", placed)
                cell.freeze()
                shapes = guard_rings.flat(cell, parent.package)
                (moved,) = [s for s in shapes if s.rect == placed.shapes[0].rect]
                self.assertEqual(moved.net, joined)
                found = guard_rings.findings(cell, parent.package, Tech(pdk), RULES)
                self.assertEqual(
                    "nring: top room" in [f.item for f in found], room, found
                )

    def test_a_column_short_of_a_contact_falls_short(self) -> None:
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _drawn(pdk)
                found = guard_rings.findings(
                    _without(cell, "contact", "left"), block.package, Tech(pdk), RULES
                )
                found = [f for f in found if not f.item.endswith(" width")]
                self.assertEqual([f.item for f in found], ["nring: left contacts"])
                (short,) = found
                self.assertTrue(short.at_least)
                self.assertEqual(short.value, short.limit - 1)
                self.assertIn("14.3.4 item 4", short.context)

    def test_a_column_s_metal_broken_falls_short(self) -> None:
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _drawn(pdk)
                found = guard_rings.findings(
                    _without(cell, "m1", "right"), block.package, Tech(pdk), RULES
                )
                self.assertIn("nring: metal", [f.item for f in found])

    def test_room_within_a_ring_falls_short(self) -> None:
        """MN's ring's top tap 2 um above MN's row leaves room below it for
        another row of contacts."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _drawn(pdk, gap=2000)
                found = guard_rings.findings(cell, block.package, Tech(pdk), RULES)
                self.assertIn("nring: top room", [f.item for f in found])
                (top,) = [f for f in found if f.item == "nring: top room"]
                self.assertIn("within its top side", top.context)
                self.assertIn("14.3.4 item 5", top.context)
                self.assertNotIn(
                    "pring", " ".join(f.item for f in found if f.item.endswith("room"))
                )

    def test_a_cell_without_a_ring_holds_none(self) -> None:
        pdk = GF180
        block, cell = _drawn(pdk)
        cell_without = Cell(cell.name)
        cell_without.shapes = list(cell.shapes)
        cell_without.freeze()
        self.assertEqual(guard_rings.held(cell_without), 0)
        self.assertEqual(
            guard_rings.findings(cell_without, block.package, Tech(pdk), RULES), []
        )

    def test_it_runs_by_the_pdk_s_answer(self) -> None:
        """gf180mcuD answers it by 14.3.4 items 4 and 5, which the sign-off
        checks' action runs; sky130A unchecked, which it lists without a
        finding."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _drawn(pdk, gap=2000)
                found = measuring.measure(cell.library(pdk.name), block.package, pdk)
                hazards = [f.hazard for f in found.findings]
                answer = signoff_lib.load(pdk).guard_rings
                if answer.HasField("limits"):
                    self.assertIn("guard_rings", found.checked)
                    self.assertIn("guard_rings", hazards)
                else:
                    self.assertNotIn("guard_rings", hazards)
                    self.assertIn("guard_rings", [u.hazard for u in found.unchecked])
        unchecked = signoff_pb2.GuardRings()
        unchecked.unchecked.reason = "a test's"
        block, cell = _drawn(GF180, gap=2000)
        self.assertEqual(
            guard_rings.findings(cell, block.package, Tech(GF180), unchecked), []
        )


def _cells(library: cell_pb2.Library, package: circuit_pb2.Package) -> _report.Cells:
    return _report.Cells(
        library.SerializeToString(),
        package.SerializeToString(),
        GF180.descriptor.SerializeToString(),
        TechError,
    )


class RustPathTest(unittest.TestCase):
    """Where the Rust path that the sign-off program reads the rings through
    (`_report.Cells`, signoff/cells/rings.rs) departs from the Python's,
    !1269's review: a chain deeper than the Python's recursion, and a side
    wider than 64 bits."""

    def test_a_deep_chain_s_rings_are_held_as_python_holds_them_unbounded(
        self,
    ) -> None:
        """A ringed cell that places a chain of 1,100 cells, each the next,
        an m2 shape at its bottom: the Rust path walks the chain, as the nets'
        walk takes any depth (decisions/layout_library.md), and finds what the
        Python finds with its recursion limit raised, where the Python raised
        a RecursionError at its own."""
        block, drawn = _drawn(GF180)
        library = drawn.library(GF180.name)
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
        cell = from_library(library)
        tech = Tech(GF180)
        rust = [
            report_pb2.SignoffFinding.FromString(f)
            for f in _cells(library, package).guard_rings(RULES.SerializeToString())
        ]
        with self.assertRaises(RecursionError):
            _python_findings(cell, package, tech, RULES)
        limit = sys.getrecursionlimit()
        sys.setrecursionlimit(5000)
        try:
            python = _python_findings(cell, package, tech, RULES)
        finally:
            sys.setrecursionlimit(limit)
        self.assertTrue(python)
        self.assertEqual(rust, python)

    def test_a_side_wider_than_64_bits_is_refused_as_an_overflow(self) -> None:
        """A ring's top whose ends hold in 64 bits and whose width doesn't:
        an OverflowError, as the other refusals past 64 bits, where the
        drawing's arithmetic of its contacts panicked."""
        block, drawn = _drawn(GF180)
        library = drawn.library(GF180.name)
        top = library.cells[0].geometry.guard_rings[0].top
        top.x0 = -(1 << 62) - 100000
        top.x1 = (1 << 62) + 100000
        with self.assertRaises(OverflowError) as raised:
            _cells(library, block.package).guard_rings(RULES.SerializeToString())
        self.assertIn("64 bits", str(raised.exception))

    def test_a_negative_pitch_s_first_contact_past_64_bits_is_refused(
        self,
    ) -> None:
        """Contacts 1,000 nm square 1,001 nm apart less, on a grid of 1 nm:
        of a ring whose top holds contacts in a region 1 nm wide at 2^63 -
        201, the first contact's edge passes 64 bits, which the last's
        doesn't show; an OverflowError, where the drawing's arithmetic
        panicked (!1269's re-check)."""
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(GF180.descriptor)
        descriptor.grid_nm = 1
        for cut in descriptor.layout.cuts:
            if cut.name == "contact":
                cut.size_nm, cut.space_nm, cut.array_space_nm = 1000, -1001, 0
        pdk = pdk_lib.Pdk(descriptor)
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
        cells = _report.Cells(
            cell.library(pdk.name).SerializeToString(),
            package.SerializeToString(),
            descriptor.SerializeToString(),
            TechError,
        )
        with self.assertRaises(OverflowError) as raised:
            cells.guard_rings(RULES.SerializeToString())
        self.assertIn("64 bits", str(raised.exception))


class SignoffTestTest(unittest.TestCase):
    """The sign-off test (signoff/answers_reading.py's `signoff`) of a
    report whose
    ring has room within it: it fails, but where the block declines the
    item; a decline of an item that doesn't fall short is refused."""

    def setUp(self) -> None:
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.report = self.directory / "signoff_report.binpb"
        self.outputs = self.directory / "outputs"
        self.outputs.mkdir()
        block, cell = _drawn(GF180, gap=2000)
        found = measuring.measure(cell.library(GF180.name), block.package, GF180)
        self.report.write_bytes(found.SerializeToString())
        # The fixture's other shortfalls, its rows' unbutted sources, its
        # rings' metal at its least and the Us of their outlines, which
        # aren't the subject here.
        self.others: list[tuple[str, str, float | None, str]] = sorted(
            {
                (
                    f.hazard,
                    f.item,
                    float(round(f.value))
                    if f.hazard in answers_reading.COUNTED
                    else None,
                    "not the subject",
                )
                for f in found.findings
                if answers_reading.falls_short(f)
                and (f.hazard != "guard_rings" or f.item.endswith(" width"))
            },
            key=lambda e: (e[0], e[1]),
        )

    def _test(self, *entries: tuple[str, str, float | None, str]) -> tuple[int, str]:
        by_check: dict[str, exceptions_pb2.CheckExceptions] = {}
        for check, item, at_most, why in (*self.others, *entries):
            message = by_check.setdefault(
                check, exceptions_pb2.CheckExceptions(check=check)
            )
            added = message.items.add(name=item, why=why)
            if at_most is not None:
                added.at_most = at_most
        listed: list[str] = []
        with tempfile.TemporaryDirectory(dir=self.directory) as listed_dir:
            for check, message in by_check.items():
                path = Path(listed_dir) / f"{check}.binpb"
                path.write_bytes(message.SerializeToString())
                listed.append(f"--listed={check}|{path}")
            printed = io.StringIO()
            with (
                mock.patch.dict(
                    os.environ, {"TEST_UNDECLARED_OUTPUTS_DIR": str(self.outputs)}
                ),
                contextlib.redirect_stdout(printed),
            ):
                code = answers_reading.main(
                    ["signoff", f"--report={self.report}", *listed]
                )
        return code, " ".join(printed.getvalue().split())

    def test_an_undeclined_room_fails(self) -> None:
        code, printed = self._test()
        self.assertEqual(code, 1, printed)
        self.assertIn("guard_rings: nring: top room", printed)

    def test_a_declined_room_passes(self) -> None:
        code, printed = self._test(("guard_rings", "nring: top room", None, "a test's"))
        self.assertEqual(code, 0, printed)

    def test_a_stale_decline_is_refused(self) -> None:
        code, printed = self._test(
            ("guard_rings", "nring: top room", None, "a test's"),
            ("guard_rings", "nring: left room", None, "a stale one"),
        )
        self.assertEqual(code, 1, printed)
        self.assertIn("guard_rings's nring: left room", printed)
        self.assertIn("doesn't fall short", printed)


if __name__ == "__main__":
    unittest.main()
