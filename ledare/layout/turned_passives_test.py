# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What Magic and netgen make of passives turned, on a PDK: each class of
resistor, turned a quarter or a half, extracts at its own width and
length, both for LVS, whose properties match, and with its parasitics; and
a MIM capacitor turned a quarter, which Magic reads with its width and
its length swapped, matches LVS's reference only where the reference
swaps them too (the crate `turned`'s `swap`, by the cell's record,
`Cell.turned`), as Ledare's own comparison of its sizes finds
(signoff/lvs/lvs.rs's `unlike`), and has its own back in the extraction
with its parasitics where the extraction is told of the turn (the crate
`turned`'s `intended`).

Each case is a procedural layout of the passives drawn and finished through
`script_layout` and `draw` (`placed_rows_testing.draw_script`).

Usage: turned_passives_test.py <pdk> <magic rlocation> <netgen rlocation>
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from ledare import units
from ledare.circuit import cards as cards_lib
from ledare.circuit import extraction_pb2
from ledare.layout import (
    dummies,
    extraction_check,
    gds,
    placed_rows_testing,
    reference_netlist,
)
from ledare.layout.cell import Cell
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.rows import placed_pb2
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic.schematic import Block, Netlist, ground, inout
from ledare.signoff.lvs import lvs_report_pb2
from ledare.toolbox.drc import drc_check
from ledare.toolbox.lvs import lvs_check
from ledare.toolbox.ngspice import simulation as simulation_lib

_PDK, _MAGIC, _NETGEN = sys.argv[1:4]
_CASES_DESCRIPTORS = own_path("ledare/layout/stick/cases/cases_descriptors.binpb")


def _tool(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _draw_direct(
    block: Block,
    pdk: pdk_lib.Pdk,
    rows: Mapping[str, str],
    exports: Sequence[tuple[str, str]],
    rail_row: str = "",
) -> Cell:
    """`block`'s passive rows, which `rows` declares by name, drawn and finished
    by `script_layout` + `draw`, exporting each `(net, row)` directly on its
    first contact and `vss` on `rail_row`'s tap rail."""
    declared = "".join(f"    {name} = {row}\n" for name, row in rows.items())
    listed = ", ".join(rows)
    exported = "".join(
        f'            expose(port("{net}"), contacts({row}, net("{net}"))[0]),\n'
        for net, row in exports
    )
    if rail_row:
        exported += f'            expose(port("vss"), route_point("{rail_row}_rail", source = "{rail_row}.rail")),\n'
    script = (
        f"def layout():\n{declared}    place_rows([{listed}])\n"
        f"    return interface(\n        exports = [\n{exported}        ],\n    )\n"
    )
    cell, _ = placed_rows_testing.draw_script(
        block,
        pdk,
        script,
        label="//ledare/layout:passives",
        descriptors=placed_rows_testing.runfile(_CASES_DESCRIPTORS),
        name="passives.stk.star",
    )
    return cell


_COLUMN_HELPER = """
def _column(net, stops):
    points = [boundary(net + "_col.bottom", layer = "m3", side = "bottom")] + stops
    points.append(boundary(net + "_col.top", layer = "m3", side = "top"))
    piece = None
    for k in range(len(points) - 1):
        piece = segment(
            "%s_col.%d" % (net, k),
            points[k],
            points[k + 1],
            layer = "m3",
            direction = "up",
        )
    return piece
"""


@dataclass(frozen=True)
class _Device:
    """A device card of an extraction's typed result: its cell and its
    parameters by name."""

    cell: str
    parameters: dict[str, str]


def _devices(path: Path) -> list[_Device]:
    """The device cards of the extraction's typed result in the file
    `path`, a binary `ledare.Extraction`, in their order."""
    extraction = extraction_pb2.Extraction.FromString(path.read_bytes())
    return [
        _Device(card.device.cell, {p.name: p.value for p in card.device.parameters})
        for card in extraction.cards
        if card.WhichOneof("element") == "device"
    ]


class TurnedPassivesTest(unittest.TestCase):
    pdk: pdk_lib.Pdk
    tech: Tech

    @classmethod
    def setUpClass(cls) -> None:
        cls.pdk = pdk_testing.load(_PDK)
        cls.tech = Tech(cls.pdk)
        cls.magic = _tool(_MAGIC)
        cls.netgen = _tool(_NETGEN)

    def _checked(
        self,
        block: Block,
        cell: Cell,
        work: Path,
        turned: frozenset[str] | None = None,
    ) -> tuple[lvs_report_pb2.LvsReport, list[_Device]]:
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
            reference_netlist.netlist(
                block.package,
                dummies.by_module(cell),
                self.pdk,
                turned={block.name: own},
            )
        )
        report = lvs_check.lvs_report(
            self.magic, self.netgen, self.pdk, path, reference, work / "lvs"
        )
        extracted = extraction_check.extract_parasitics(
            self.magic,
            self.pdk,
            path,
            work / "pex",
            block.package,
            cells=cell.library(self.pdk.name),
        )
        return report, _devices(extracted)

    def test_every_resistor_extracts_at_its_size_at_every_turn(self) -> None:
        for c in self.pdk.descriptor.resistor_classes:
            resistor = self.pdk.resistor_class(c.name).resistor(l=5 * c.min_length_nm)
            netlist = Netlist()
            netlist.add("R1", resistor, a="a", b="b", body="vss")
            block = netlist.build("resistor", [inout("a"), inout("b"), ground("vss")])
            sizes = {}
            for turn in (0, 90, 180, 270):
                with self.subTest(resistor=c.name, turn=turn):
                    turned = f', turned = {{part("R1"): {turn}}}' if turn else ""
                    cell = _draw_direct(
                        block,
                        self.pdk,
                        {"r": f'resistors("r", "R1", tap = "down"{turned})'},
                        [("a", "r"), ("b", "r")],
                        rail_row="r",
                    )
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
        turned = f', turned = {{part("C1"): {turn}}}' if turn else ""
        return _draw_direct(
            block,
            self.pdk,
            {
                "c": f'capacitors("c", "C1", contacts = "right"{turned})',
                "r": 'resistors("r", "R1", tap = "down")',
            },
            [("a", "c"), ("b", "c"), ("c", "r"), ("d", "r")],
            rail_row="r",
        )

    def _size(self, cards: list[_Device], cell: str) -> tuple[str, str]:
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
                extraction_check.extract_parasitics(
                    self.magic,
                    self.pdk,
                    path,
                    Path(work) / name,
                    block.package,
                    cells=cells,
                )
                for name, cells in (
                    ("told", cell.library(self.pdk.name)),
                    ("untold", None),
                )
            )
            width, length = self._size(_devices(told), cell_name)
            self.assertEqual(self._size(_devices(untold), cell_name), (length, width))
        self.assertNotEqual(width, length)

    def _stacked(
        self,
        block: Block,
        rows: Sequence[str],
        names: tuple[str, str],
        *,
        as_units: bool = False,
    ) -> tuple[Cell, placed_pb2.Rows]:
        """R1's resistor row below the two capacitor rows `rows` (named
        `names`, top to bottom), routed to an m3 column for a on the left and
        an m3 column for b on the right, and R1's terminals exported directly,
        drawn and finished through `script_layout` + `draw`."""
        top_name, bot_name = names
        declared = "".join(
            f"    {name} = {row}\n"
            for name, row in zip(
                (*names, "r"),
                (*rows, 'resistors("r", "R1", tap = "down")'),
                strict=True,
            )
        )
        if not as_units:
            body = (
                'top = "m5" if pdk() == "gf180mcuD" else "m4"\n'
                + _COLUMN_HELPER
                + f"""
def layout():
{declared}    place_rows([{top_name}, {bot_name}, r])
    a_stops = []
    b_stops = []
    for row in ({bot_name}, {top_name}):
        [ca] = contacts(row, net("a"))
        [cb] = contacts(row, net("b"))
        da = via(row.name + ".a.drop", bottom = "m3", top = top)
        segment(row.name + ".a.run", da, ca, layer = top, direction = "right")
        a_stops.append(da)
        db = via(row.name + ".b.drop", bottom = "m3", top = top)
        segment(row.name + ".b.run", cb, db, layer = top, direction = "right")
        b_stops.append(db)
    a_col = _column("a", a_stops)
    b_col = _column("b", b_stops)
    for row in ({top_name}, {bot_name}, r):
        left_to_right(a_col, bound(row), name = "a." + row.name)
        left_to_right(bound(row), b_col, name = "b." + row.name)
    return interface(
        exports = [
            expose(port("a"), run(a_col)),
            expose(port("b"), run(b_col)),
            expose(port("c"), contacts(r, net("c"))[0]),
            expose(port("d"), contacts(r, net("d"))[0]),
            expose(port("vss"), route_point("r_rail", source = "r.rail")),
        ],
    )
"""
            )
        else:
            body = (
                'plate = "m4" if pdk() == "gf180mcuD" else "m3"\n'
                'above_plate = "m5" if pdk() == "gf180mcuD" else "m4"\n'
                + _COLUMN_HELPER
                + f"""
def _foot(row, below):
    [fb] = contacts(row, net("b"))
    land = via(row.name + ".b.via", bottom = plate, top = above_plate)
    segment(row.name + ".b.stub", fb, land, layer = plate, direction = "down")
    db = via(row.name + ".b.drop", bottom = "m3", top = above_plate)
    trk = segment(row.name + ".b.track", land, db, layer = above_plate, direction = "right")
    top_to_bottom(bound(row), trk, bound(below), name = row.name + ".channel")
    return db

def layout():
{declared}    place_rows([{top_name}, {bot_name}, r])
    a_stops = []
    for row in ({bot_name}, {top_name}):
        [ca] = contacts(row, net("a"))
        da = via(row.name + ".a.drop", bottom = "m3", top = above_plate)
        segment(row.name + ".a.run", da, ca, layer = above_plate, direction = "right")
        a_stops.append(da)
    b_bot = _foot({bot_name}, r)
    b_top = _foot({top_name}, {bot_name})
    a_col = _column("a", a_stops)
    b_col = _column("b", [b_bot, b_top])
    for row in ({top_name}, {bot_name}, r):
        left_to_right(a_col, bound(row), name = "a." + row.name)
        left_to_right(bound(row), b_col, name = "b." + row.name)
    return interface(
        exports = [
            expose(port("a"), run(a_col)),
            expose(port("b"), run(b_col)),
            expose(port("c"), contacts(r, net("c"))[0]),
            expose(port("d"), contacts(r, net("d"))[0]),
            expose(port("vss"), route_point("r_rail", source = "r.rail")),
        ],
    )
"""
            )
        return placed_rows_testing.draw_script(
            block,
            self.pdk,
            body,
            label="//ledare/layout:stacked",
            descriptors=placed_rows_testing.runfile(_CASES_DESCRIPTORS),
            name="stacked.stk.star",
        )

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
        unit_m = simulation_lib.cards_of(self.pdk).length_unit_m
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
                        'capacitors("c1", "C1", contacts = "right", turned = {part("C1"): 90})',
                        'capacitors("c2", "C2", contacts = "right")',
                    ),
                    ("c1", "c2"),
                )
                with tempfile.TemporaryDirectory() as work:
                    report, cards = self._checked(block, cell, Path(work))
                self.assertTrue(report.netlists_match, report.result)
                self.assertTrue(report.properties_match, report.result)
                self.assertEqual(list(report.unlike_sizes), [])
                # Each card's width and length, in um.
                sizes = sorted(
                    tuple(
                        round(cards_lib.number(k.parameters[name]) * unit_m * 1e6, 3)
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
                'capacitor_units("across", "C1", legs = "down", turned = {part("C1"): 90})',
            )
            with self.subTest(width=width, length=length):
                if width != length:
                    # The rows' placement refuses them, as `finish` refused
                    # units drawn one by one.
                    with self.assertRaisesRegex(
                        LayoutError,
                        "C1 isn't square, but row 'across' turns its units a quarter",
                    ):
                        self._stacked(block, rows, ("upright", "across"), as_units=True)
                    continue
                cell, lowered_rows = self._stacked(
                    block, rows, ("upright", "across"), as_units=True
                )
                (record,) = cell.turned
                plate = self.tech.rules.capacitors[0].plate
                # The turned unit's top plate, as drawn in the cell: the one
                # plate under the `across` row's terminal a, found apart
                # from the rows' owners, which the record is made from.
                (across_row,) = [r for r in lowered_rows.rows if r.name == "across"]
                (terminal,) = [
                    c for c in across_row.contacts if c.name == "across.C1.a.0"
                ]
                (across,) = [
                    shape.rect
                    for shape in cell.shapes
                    if shape.layer == plate
                    and shape.rect.overlaps(Rect.of(terminal.shape.rect))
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
                turns = ", ".join(f'part("{n}"): {a}' for n, a in turned.items())
                cell = _draw_direct(
                    block,
                    self.pdk,
                    {
                        "row": f'resistors("row", "{names}", tap = "down", turned = {{{turns}}})'
                    },
                    [(p, "row") for p in ports],
                    rail_row="row",
                )
                self.assertEqual(self._drc(cell), [])


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
