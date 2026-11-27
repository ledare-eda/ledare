"""What Magic and netgen make of passives turned, on a PDK: each class of
resistor, turned a quarter or a half, extracts at its own width and
length, both for LVS, whose properties match, and with its parasitics; and
a MIM capacitor turned a quarter, which Magic reads with its width and
its length swapped, matches LVS's reference only where the reference
swaps them too (`turned.swap`, by the cell's record, `Cell.turned`), as
Ledare's own comparison of its sizes finds (signoff/lvs/lvs.rs's `unlike`),
and has its own back in the extraction with its parasitics where the
extraction is told of the turn (`turned.intended`).

Each case is a layout of the passives alone, its terminals pinned, each a
passive row turned by its `turned`, placed from a procedural layout of the
rows alone, as the drawing step's script mode places them
(`script_rows.rows`).

Usage: turned_passives_test.py <pdk> <magic rlocation> <netgen rlocation>
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare import units
from ledare.circuit.external_spice import Card, number, parse, vocabulary
from ledare.layout import cell_pb2, dummies, extraction, gds
from ledare.layout import turned as turned_lib
from ledare.layout.cell import Cell
from ledare.layout.devices import primitives
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout, LayoutError, NativeRows
from ledare.layout.rows.native import CapacitorUnits, NativeRow
from ledare.layout.stick.cases import script_rows
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block, Netlist, ground, inout
from ledare.signoff.drc import drc_check
from ledare.signoff.lvs import lvs_check, lvs_report_pb2

_PDK, _MAGIC, _NETGEN = sys.argv[1:4]


def _tool(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _placed(block: Block, pdk: pdk_lib.Pdk, *rows: str) -> tuple[Layout, NativeRows]:
    """`block`'s passive rows, each a script's row (`resistors("r", "R1")`),
    from the top down, placed from a procedural layout of the rows alone,
    as the drawing step's script mode places them (`script_rows.rows`)."""
    layout = Layout(block, pdk)
    listed = "".join(f"        {row},\n" for row in rows)
    script = f"def layout():\n    place_rows([\n{listed}    ])\n"
    return layout, script_rows.rows(layout, "passives.stk.star", text=script)


def _pinned(layout: Layout, native: NativeRows, *names: str) -> Cell:
    """`layout` finished, each terminal of the rows `names` (all, where it
    names none), their taps' rails among them, its net's pin."""
    for row in native.rows:
        if names and row.declaration.name not in names:
            continue
        for contact in [*row.contacts, *([row.rail] if row.rail else [])]:
            shape = contact.shape
            if shape.net not in {p.net for p in layout.cell.pins}:
                layout.cell.pin(shape.net, shape.layer, shape.rect)
    return layout.finish()


def _row(native: NativeRows, name: str) -> NativeRow:
    (found,) = [r for r in native.rows if r.declaration.name == name]
    return found


class TurnedPassivesTest(unittest.TestCase):
    pdk: pdk_lib.Pdk
    tech: Tech

    @classmethod
    def setUpClass(cls) -> None:
        cls.pdk = pdk_lib.load(_PDK)
        cls.tech = Tech(cls.pdk)
        cls.magic = _tool(_MAGIC)
        cls.netgen = _tool(_NETGEN)

    def _checked(
        self,
        block: Block,
        cell: Cell,
        work: Path,
        turned: frozenset[str] | None = None,
    ) -> tuple[lvs_report_pb2.LvsReport, list[Card]]:
        """`cell`'s LVS report against the reference of `block`, which
        swaps the sizes of the capacitors that the cell turns a quarter
        where `turned` is None, and of those that `turned` names
        otherwise; and the device cards of its extraction with its
        parasitics, told of the cell's quarter turns."""
        path = work / "cell.gds"
        gds.write(cell, self.tech, path)
        own = frozenset(t.device for t in cell.turned) if turned is None else turned
        reference = work / "reference.spice"
        reference.write_text(
            dummies.netlist(
                block.package,
                dummies.by_module(cell),
                self.pdk.descriptor,
                turned={block.name: own},
            )
        )
        report = lvs_check.lvs_report(
            self.magic, self.netgen, self.pdk, path, reference, work / "lvs"
        )
        extracted = extraction.extract_parasitics(
            self.magic,
            self.pdk,
            path,
            work / "pex",
            block.package,
            turned=turned_lib.standing(
                cell.library(self.pdk.name), self.pdk.descriptor
            ),
        )
        spice = parse(
            block.name, extracted.read_text(), vocabulary(self.pdk.descriptor)
        )
        return report, list(spice.cards)

    def test_every_resistor_extracts_at_its_size_at_every_turn(self) -> None:
        for c in self.pdk.descriptor.resistor_classes:
            resistor = self.pdk.resistor_class(c.name).resistor(l=5 * c.min_length_nm)
            netlist = Netlist()
            netlist.add("R1", resistor, a="a", b="b", body="vss")
            block = netlist.build("resistor", [inout("a"), inout("b"), ground("vss")])
            sizes = {}
            for turn in (0, 90, 180, 270):
                with self.subTest(resistor=c.name, turn=turn):
                    turned = f', turned = {{"R1": {turn}}}' if turn else ""
                    layout, native = _placed(
                        block, self.pdk, f'resistors("r", "R1"{turned})'
                    )
                    cell = _pinned(layout, native)
                    self.assertEqual(
                        [(t.device, t.rotation) for t in cell.turned],
                        [("R1", turn)] if turn % 180 else [],
                    )
                    with tempfile.TemporaryDirectory() as work:
                        report, cards = self._checked(block, cell, Path(work))
                    self.assertTrue(report.netlists_match, report.result)
                    self.assertTrue(report.properties_match, report.result)
                    (card,) = [k for k in cards if k.cell == c.cell]
                    sizes[turn] = card.parameters
            with self.subTest(resistor=c.name):
                self.assertEqual(
                    len({str(sorted(s.items())) for s in sizes.values()}), 1
                )

    def _capacitor(self) -> tuple[Block, str]:
        """A MIM capacitor 5 um wide and 8 um long from a to b, and a
        resistor apart, from c to d, whose tap ties the substrate to vss,
        as an extraction needs one; and the class's cell as Magic extracts
        it."""
        mim = self.pdk.capacitor_class("mim")
        netlist = Netlist()
        netlist.add("C1", mim.capacitor(w=units.um(5), l=units.um(8)), a="a", b="b")
        unit = self.pdk.resistor_class("poly_high").resistor(l=units.um(4))
        netlist.add("R1", unit, a="c", b="d", body="vss")
        ports = [inout(n) for n in "abcd"] + [ground("vss")]
        return netlist.build("capacitor", ports), (
            mim.descriptor.extracted_cell or mim.descriptor.cell
        )

    def _turned_capacitor(self, block: Block, turn: int) -> Cell:
        """C1 turned `turn` in a capacitor row above R1's resistor row, each
        terminal pinned."""
        turned = f', turned = {{"C1": {turn}}}' if turn else ""
        layout, native = _placed(
            block,
            self.pdk,
            f'capacitors("c", "C1", contacts = "right"{turned})',
            'resistors("r", "R1")',
        )
        return _pinned(layout, native)

    def _size(self, cards: list[Card], cell: str) -> tuple[str, str]:
        """The width and the length of the netlist's one capacitor."""
        (card,) = [k for k in cards if k.cell == cell]
        (descriptor,) = [
            c for c in self.pdk.descriptor.capacitor_classes if c.name == "mim"
        ]
        spice = descriptor.spice
        return card.parameters[spice.width], card.parameters[spice.length]

    def test_a_capacitor_turned_a_quarter(self) -> None:
        block, cell_name = self._capacitor()
        upright = self._turned_capacitor(block, 0)
        with tempfile.TemporaryDirectory() as work:
            report, cards = self._checked(block, upright, Path(work))
        self.assertTrue(report.netlists_match and report.properties_match, report)
        own = self._size(cards, cell_name)
        for turn in (90, 270):
            with self.subTest(turn=turn):
                cell = self._turned_capacitor(block, turn)
                self.assertEqual(
                    [(t.device, t.rotation) for t in cell.turned], [("C1", turn)]
                )
                with tempfile.TemporaryDirectory() as work:
                    report, cards = self._checked(block, cell, Path(work))
                self.assertTrue(report.netlists_match, report.result)
                self.assertTrue(report.properties_match, report.result)
                self.assertEqual(list(report.unlike_sizes), [])
                self.assertEqual(self._size(cards, cell_name), own)
                # A reference that doesn't swap them: netgen, which takes
                # the MIM capacitor for a black box, matches, and Ledare's
                # own comparison of the sizes doesn't.
                with tempfile.TemporaryDirectory() as work:
                    unswapped, _ = self._checked(block, cell, Path(work), frozenset())
                self.assertTrue(unswapped.netlists_match, unswapped.result)
                self.assertFalse(unswapped.properties_match)
                (problem,) = unswapped.unlike_sizes
                self.assertIn("8 by 5 um as extracted, but", problem)
                self.assertIn("5 by 8 um in the schematic", problem)

    def test_an_extraction_not_told_of_the_turn_swaps_the_figures(self) -> None:
        block, cell_name = self._capacitor()
        cell = self._turned_capacitor(block, 90)
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "cell.gds"
            gds.write(cell, self.tech, path)
            told, untold = (
                extraction.extract_parasitics(
                    self.magic,
                    self.pdk,
                    path,
                    Path(work) / name,
                    block.package,
                    turned=turned,
                ).read_text()
                for name, turned in (
                    (
                        "told",
                        turned_lib.standing(
                            cell.library(self.pdk.name), self.pdk.descriptor
                        ),
                    ),
                    ("untold", []),
                )
            )
        vocabulary_ = vocabulary(self.pdk.descriptor)
        width, length = self._size(
            list(parse(block.name, told, vocabulary_).cards), cell_name
        )
        self.assertEqual(
            self._size(list(parse(block.name, untold, vocabulary_).cards), cell_name),
            (length, width),
        )
        self.assertNotEqual(width, length)

    def _stacked(self, block: Block, rows: Sequence[str]) -> tuple[Cell, NativeRows]:
        """R1's resistor row below the capacitor rows `rows`, each a
        script's row, stacked as the rows' placement stacks them, as far
        apart as their own rules ask and the PDK's fill exclusion's space,
        which their bottom plates' own exclusions keep where no statement
        merges them (GF180MCU's DE.4, 20 um), as `finish` holds them; the
        column of a left of them and of b right of them, on m3 over the
        cell's height; each capacitor's terminals a and b run on their
        metal straight across to their columns, as `Layout.route` ran them,
        with a stack of vias of two cuts along y up to the column there, a
        unit's foot's run dropping clear of its plate first;
        the columns and R1's terminals pinned. Written into the cell, then
        finished; with the rows as placed."""
        layout, native = _placed(block, self.pdk, *rows, 'resistors("r", "R1")')
        tech = layout.tech
        wide = tech.width("m3")
        for cut in tech.rules.cuts:
            if cut.above == "m3" or "m3" in cut.below:
                pad = primitives.via_pad(tech, "m3", cut.name, horizontal=False)
                wide = max(wide, pad.width)
        wide = -(-wide // (2 * tech.grid)) * 2 * tech.grid
        pitch = -(-(wide + tech.drawn_space("m3")) // (2 * tech.grid)) * 2 * tech.grid
        capacitors = [r for r in native.rows if r.declaration.name != "r"]
        box = Rect.bounding(r.envelope for r in native.rows)
        clearance = max(r.clearance for r in capacitors)
        x_a = tech.snap_down(box.x0 - clearance - pitch)
        x_b = tech.snap_up(box.x1 + clearance + pitch)
        cell = layout.cell
        drawn = cell_pb2.Shape.GENERATED
        for row in capacitors:
            for contact in row.contacts:
                net = contact.shape.net
                x = x_a if net == "a" else x_b
                start = contact.shape
                y = tech.snap_down(start.rect.cy)
                half = -(-tech.width(start.layer) // (2 * tech.grid)) * tech.grid
                sx = tech.snap_down(start.rect.cx)
                if isinstance(row.declaration, CapacitorUnits) and net == "b":
                    # A unit's foot stands just below its plate: the run
                    # drops clear of the plate before it turns across.
                    low = tech.snap_down(
                        start.rect.y0 - tech.drawn_space(start.layer) - 2 * half
                    )
                    cell.add(
                        start.layer,
                        Rect(sx - half, low - half, sx + half, y + half),
                        net,
                        drawn,
                    )
                    y = low
                cell.add(
                    start.layer,
                    Rect(min(sx, x) - half, y - half, max(sx, x) + half, y + half),
                    net,
                    drawn,
                )
                low, high = sorted((start.layer, "m3"), key=tech.conductors.index)
                if low != high:
                    for s in primitives.via(
                        tech,
                        low,
                        high,
                        x,
                        y,
                        net,
                        regions=primitives.row_regions(tech, low, high, 2, "y"),
                    ):
                        cell.add(s.layer, s.rect, s.net, drawn)
        extent = Rect.bounding(s.rect for s in cell.shapes)
        for net, x in (("a", x_a), ("b", x_b)):
            column = Rect(x - wide // 2, extent.y0, x - wide // 2 + wide, extent.y1)
            cell.add("m3", column, net, drawn)
            cell.pin(net, "m3", column)
        return _pinned(layout, native, "r"), native

    def test_of_two_capacitors_in_parallel_the_turned_one_is_swapped_back(
        self,
    ) -> None:
        """C1, 5 um wide and 8 um long, turned a quarter, and C2, upright,
        both on a and b, C2 6 wide and 9 long, or 8 wide and 5 long, which
        Magic reads as it reads C1, 8 by 5: LVS's reference states C1
        swapped and matches, and the extraction, which finds each card by
        its nodes and the size that Magic read at its plate, gives back
        C1's 5 by 8 alone and keeps C2's own. (Here each capacitor's
        terminals are nodes of their own of the nets' networks; extraction_test's
        `PlatePointsTest` holds two capacitors on the same nodes, whose cards
        Magic numbered in the other order.)"""
        mim = self.pdk.capacitor_class("mim")
        spice = mim.descriptor.spice
        cell_name = mim.descriptor.extracted_cell or mim.descriptor.cell
        unit_m = self.pdk.descriptor.simulation.length_unit_m
        for c2 in ((6, 9), (8, 5)):
            with self.subTest(c2=c2):
                netlist = Netlist()
                netlist.add(
                    "C1", mim.capacitor(w=units.um(5), l=units.um(8)), a="a", b="b"
                )
                netlist.add(
                    "C2",
                    mim.capacitor(w=units.um(c2[0]), l=units.um(c2[1])),
                    a="a",
                    b="b",
                )
                unit = self.pdk.resistor_class("poly_high").resistor(l=units.um(4))
                netlist.add("R1", unit, a="c", b="d", body="vss")
                block = netlist.build(
                    "parallel", [inout(n) for n in "abcd"] + [ground("vss")]
                )
                cell, _ = self._stacked(
                    block,
                    (
                        'capacitors("c1", "C1", contacts = "right", turned = {"C1": 90})',
                        'capacitors("c2", "C2", contacts = "right")',
                    ),
                )
                with tempfile.TemporaryDirectory() as work:
                    report, cards = self._checked(block, cell, Path(work))
                self.assertTrue(report.netlists_match, report.result)
                self.assertTrue(report.properties_match, report.result)
                self.assertEqual(list(report.unlike_sizes), [])
                # Each card's width and length, in um.
                sizes = sorted(
                    tuple(
                        round(number(k.parameters[name]) * unit_m * 1e6, 3)
                        for name in (spice.width, spice.length)
                    )
                    for k in cards
                    if k.cell == cell_name
                )
                self.assertEqual(
                    sizes, sorted([(5.0, 8.0), (float(c2[0]), float(c2[1]))])
                )

    def test_a_square_capacitors_units_may_stand_turned_unalike(self) -> None:
        """Two units of one capacitor, one upright and one turned a quarter:
        square, they extract alike, and `finish` takes them, recording the
        turned unit's plate alone, which LVS matches; not square, Magic
        reads them unalike, which no reference can state, and `finish`
        refuses them."""
        mim = self.pdk.capacitor_class("mim")
        for width, length in ((5, 5), (5, 8)):
            netlist = Netlist()
            cap = mim.capacitor(w=units.um(width), l=units.um(length), multiplier=2)
            netlist.add("C1", cap, a="a", b="b")
            unit = self.pdk.resistor_class("poly_high").resistor(l=units.um(4))
            netlist.add("R1", unit, a="c", b="d", body="vss")
            block = netlist.build("units", [inout(n) for n in "abcd"] + [ground("vss")])
            # Each unit in a row of its own, as a row turns all of a
            # capacitor's units alike.
            rows = (
                'capacitor_units("upright", "C1", legs = "down")',
                'capacitor_units("across", "C1", legs = "down", turned = {"C1": 90})',
            )
            with self.subTest(width=width, length=length):
                if width != length:
                    # The rows' placement refuses them, as `finish` refused
                    # units drawn one by one.
                    with self.assertRaisesRegex(
                        LayoutError,
                        "C1 isn't square, but row 'across' turns its units a quarter",
                    ):
                        self._stacked(block, rows)
                    continue
                cell, native = self._stacked(block, rows)
                (record,) = cell.turned
                plate = self.tech.rules.capacitors[0].plate
                # The turned unit's top plate, as drawn in the cell: the one
                # plate under the `across` row's terminal a, found apart
                # from the rows' owners, which the record is made from.
                terminal = native.row("across").terminal("C1", "a.0")
                assert terminal is not None
                (across,) = [
                    shape.rect
                    for shape in cell.shapes
                    if shape.layer == plate and shape.rect.overlaps(terminal.shape.rect)
                ]
                self.assertEqual(list(record.plates), [across])
                with tempfile.TemporaryDirectory() as work:
                    report, _ = self._checked(block, cell, Path(work))
                self.assertTrue(report.netlists_match, report.result)
                self.assertTrue(report.properties_match, report.result)
                self.assertEqual(list(report.unlike_sizes), [])

    def _drc(self, cell: Cell) -> list[str]:
        """The rules that `cell` breaks, each with its count."""
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "cell.gds"
            gds.write(cell, self.tech, path)
            report = drc_check.drc_report(self.pdk, path, Path(work) / "drc")
        return [
            f"{rule.name or rule.description}: {rule.violations}"
            for rule in report.rules
            if rule.violations
        ]

    def test_resistors_laid_across_pass_drc(self) -> None:
        """A resistor of two strips turned a quarter, whose strips' implants
        and markers stand one above the other, merged before it turns; and a
        row of a resistor upright beside one turned, whose markers of other
        heights keep their layers' space: each passes DRC."""
        poly = self.pdk.resistor_class("poly_high")
        cases = {
            "two strips turned": ("R1", {"R1": 90}, 2),
            "upright beside turned": ("R1 R2", {"R2": 90}, 1),
            "turned beside upright": ("R1 R2", {"R1": 270}, 1),
            "two strips turned beside one upright": ("R1 R2", {"R1": 90}, 2),
        }
        for case, (names, turned, strips) in cases.items():
            with self.subTest(case):
                netlist = Netlist()
                ends = {"R1": ("a", "b"), "R2": ("c", "d")}
                for name in names.split():
                    a, b = ends[name]
                    netlist.add(
                        name,
                        poly.resistor(l=units.um(4), multiplier=strips),
                        a=a,
                        b=b,
                        body="vss",
                    )
                ports = [n for name in names.split() for n in ends[name]]
                block = netlist.build(
                    "across", [inout(n) for n in ports] + [ground("vss")]
                )
                turns = ", ".join(f'"{n}": {a}' for n, a in turned.items())
                layout, native = _placed(
                    block,
                    self.pdk,
                    f'resistors("row", "{names}", turned = {{{turns}}})',
                )
                cell = _pinned(layout, native)
                self.assertEqual(self._drc(cell), [])


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
