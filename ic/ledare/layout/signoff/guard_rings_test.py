"""Tests the guard rings' check of cells (guard_rings.py) whose rows the
rows draw with rings (`ring`) on both PDKs: a ring of the substrate's taps
around an NMOS row and one of a well's around a PMOS row, turned up and
down, which hold as many contacts as fit, their metal closed, with no room
beside them; a column's contact taken out, a piece of a column's metal
taken out, and a gap within a ring wide enough for another row of
contacts, each a finding; a cell without a ring, none; and the check's
run by the PDK's answer."""

from __future__ import annotations

import contextlib
import io
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from ic.ledare.layout import answers_reading
from ic.ledare.layout import layout as layout_module
from ic.ledare.layout.cell import Cell, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, ring, row, tap
from ic.ledare.layout.signoff import guard_rings, main
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import signoff as signoff_lib
from ic.ledare.pdk import signoff_pb2
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout, supply

PDKS = ("gf180mcuD", "sky130A")
GF180 = pdk_lib.load("gf180mcuD")
RULES = signoff_lib.load(GF180).guard_rings


def _block(pdk: pdk_lib.Pdk) -> Block:
    """An NMOS, MN, from y to vss, and a PMOS, MP, from y to vdd, each of
    two fingers 1 um wide, gated by a."""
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
    return netlist.build(
        "guarded", [inout("y"), inout("a"), supply("vdd"), ground("vss")]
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
    above MN's row, or as near as the rules let it, the rings' taps of
    `contact_rows` rows of contacts, in `block`, or `_block`'s; unrouted,
    its rings recorded as `finish` records them."""
    block = block or _block(pdk)
    layout = Layout(block, pdk)
    rows = (
        *ring(
            tap("vdd", name="top", contact_rows=contact_rows),
            row("MP", name="p", sd="up" if up else "down"),
            tap("vdd", name="well", contact_rows=contact_rows),
            name="pring",
        ),
        *ring(
            tap("vss", name="substrate", contact_rows=contact_rows),
            row("MN", name="n", sd="down" if up else "up"),
            tap("vss", name="bottom", contact_rows=contact_rows),
            name="nring",
        ),
    )
    gaps = [0, 0, 0, gap, 0] if gap else []
    native = layout.place_rows(*rows, gaps=gaps)
    layout.cell.guard_rings = layout_module._guard_rings(native)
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


class FindingsTest(unittest.TestCase):
    def test_rings_as_the_rows_draw_them_fall_short_of_nothing(self) -> None:
        for name in PDKS:
            for up in (True, False):
                with self.subTest(name, up=up):
                    pdk = pdk_lib.load(name)
                    block, cell = _drawn(pdk, up)
                    tech = Tech(pdk)
                    self.assertEqual(guard_rings.held(cell), 2)
                    self.assertEqual(
                        guard_rings.findings(cell, block.package, tech, RULES), []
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
                        guard_rings.findings(cell, block.package, tech, RULES), []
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
                self.assertNotIn("pring", " ".join(f.item for f in found))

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
                found = main.measure(cell.library(pdk.name), block.package, pdk)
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


class SignoffTestTest(unittest.TestCase):
    """The sign-off test (answers_reading.py's `signoff`) of a report whose
    ring has room within it: it fails, but where the block declines the
    item; a decline of an item that doesn't fall short is refused."""

    def setUp(self) -> None:
        directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.report = directory / "signoff_report.binpb"
        self.outputs = directory / "outputs"
        self.outputs.mkdir()
        block, cell = _drawn(GF180, gap=2000)
        found = main.measure(cell.library(GF180.name), block.package, GF180)
        self.report.write_bytes(found.SerializeToString())
        # The fixture's other shortfalls, its rows' unbutted sources, which
        # aren't the subject here.
        self.others = sorted(
            {
                f"--known={f.hazard}|{f.item}||not the subject"
                for f in found.findings
                if answers_reading.falls_short(f) and f.hazard != "guard_rings"
            }
        )

    def _test(self, *arguments: str) -> tuple[int, str]:
        printed = io.StringIO()
        with (
            mock.patch.dict(
                os.environ, {"TEST_UNDECLARED_OUTPUTS_DIR": str(self.outputs)}
            ),
            contextlib.redirect_stdout(printed),
        ):
            code = answers_reading.main(
                ["signoff", f"--report={self.report}", *self.others, *arguments]
            )
        return code, " ".join(printed.getvalue().split())

    def test_an_undeclined_room_fails(self) -> None:
        code, printed = self._test()
        self.assertEqual(code, 1, printed)
        self.assertIn("guard_rings: nring: top room", printed)

    def test_a_declined_room_passes(self) -> None:
        code, printed = self._test("--known=guard_rings|nring: top room||a test's")
        self.assertEqual(code, 0, printed)

    def test_a_stale_decline_is_refused(self) -> None:
        code, printed = self._test(
            "--known=guard_rings|nring: top room||a test's",
            "--known=guard_rings|nring: left room||a stale one",
        )
        self.assertEqual(code, 1, printed)
        self.assertIn("guard_rings's nring: left room", printed)
        self.assertIn("doesn't fall short", printed)


if __name__ == "__main__":
    unittest.main()
