# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests passive_units.py: the strips and plates of resistors and MIM
capacitors as the PDK's device library draws them on each PDK
(`passives`), and drawn with shapes:
turned, in an n-well, placed in a parent, dummies on one net, and each
way that shapes can fail to be a unit of one device."""

from __future__ import annotations

import unittest

from ledare import units
from ledare.layout import subcells
from ledare.layout.cell import Cell, PassiveUnitRecord, TurnedDeviceRecord
from ledare.layout.devices import passives
from ledare.layout.geometry import Rect, Transform
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block, Netlist, ground, inout
from ledare.schematic.testing import fragment
from ledare.signoff.passive_units import Unit, UnitError, placed
from ledare.signoff.passive_units import units as found_units

PDKS = ("gf180mcuD", "sky130A")


def _resistors(pdk: Pdk, *devices: tuple[str, str, str, int]) -> Block:
    """Resistors of `pdk`'s poly_high, 5 um long, (name, a, b, multiplier)
    each, their bodies on vss."""
    netlist = Netlist()
    for name, a, b, multiplier in devices:
        unit = pdk.resistor_class("poly_high").resistor(
            l=units.um(5), multiplier=multiplier
        )
        netlist.add(name, unit, a=a, b=b, body="vss")
    nets = sorted({net for _, a, b, _ in devices for net in (a, b)} - {"vss"})
    return netlist.build("resistors", [*(inout(n) for n in nets), ground("vss")])


def _capacitors(pdk: Pdk, *devices: tuple[str, str, str, int]) -> Block:
    """MIM capacitors of `pdk`, 6 um square, (name, a, b, multiplier) each."""
    netlist = Netlist()
    for name, a, b, multiplier in devices:
        unit = pdk.capacitor_class("mim").capacitor(
            w=units.um(6), l=units.um(6), multiplier=multiplier
        )
        netlist.add(name, unit, a=a, b=b)
    return fragment(netlist, "capacitors")


def _units(block: Block, cell: Cell, pdk: Pdk) -> list[Unit]:
    cell.freeze()
    return found_units(cell, block.package, pdk.descriptor.layout)


def drawn(
    block: Block, *devices: passives.Drawing | tuple[passives.Drawing, Transform]
) -> Cell:
    """A cell of `block` with the shapes of `devices`, as the PDK's device
    library draws them (`passives`), each where its transform puts it,
    unrouted, as the rules measure units and not wires."""
    cell = Cell(block.name)
    for device in devices:
        drawing, placed = device if isinstance(device, tuple) else (device, Transform())
        for shape in drawing.shapes:
            moved = shape.transformed(placed)
            cell.add(moved.layer, moved.rect, moved.net)
    return cell


def strip(
    cell: Cell,
    x: int,
    below: str,
    above: str,
    *,
    y: int = 0,
    width: int = 1000,
    length: int = 5000,
    cuts: tuple[int, int] = (1, 1),
) -> None:
    """A strip drawn with shapes, upright at (x, y): its body `width` by
    `length` on "resistor", a head 1 um long on "poly" below it, of net
    `below`, and one above it, of `above`, with `cuts` contacts in them, 0.2
    um each, the lower head's first."""
    cell.add("resistor", Rect(x, y, x + width, y + length))
    for net, y0, count in ((below, y - 1000, cuts[0]), (above, y + length, cuts[1])):
        cell.add("poly", Rect(x, y0, x + width, y0 + 1000), net)
        for k in range(count):
            cell.add(
                "contact",
                Rect(x + 100 + 300 * k, y0 + 400, x + 300 + 300 * k, y0 + 600),
                net,
            )


def plate(
    cell: Cell,
    x: int,
    y: int,
    top: str,
    bottom: str,
    size: int = 6000,
    height: int | None = None,
) -> None:
    """A MIM drawn with gf180mcuD's layers: its top plate `size` wide and
    `height` high, square where not given, at (x, y) on "capm", of net
    `top`, over a bottom plate of `bottom` on "m4" 0.6 um beyond it."""
    high = size if height is None else height
    cell.add("capm", Rect(x, y, x + size, y + high), top)
    cell.add("m4", Rect(x - 600, y - 600, x + size + 600, y + high + 600), bottom)


class DrawnTest(unittest.TestCase):
    """Passives as the PDK's device library draws them, on each PDK."""

    def test_a_row_of_resistors(self) -> None:
        """Each multiplier is a strip, upright, terminal a at its top but
        where the row turns it over; its heads' cuts and its well are
        given."""
        for name in PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                block = _resistors(pdk, ("R1", "a", "m", 2), ("R2", "m", "b", 2))
                tech = Tech(pdk)
                devices = {d.name: d.pdk_resistor for d in block.module.netlist.devices}
                row = passives.matched_heads(
                    tech,
                    passives.resistors(
                        tech,
                        [(n, devices[n]) for n in ("R1", "R2")],
                        ("R2",),
                        tap="down",
                    ),
                )
                found = _units(block, drawn(block, row), pdk)
                self.assertEqual([u.device for u in found], ["R1", "R1", "R2", "R2"])
                for u in found:
                    self.assertEqual(u.kind, "resistor")
                    self.assertEqual(u.direction, "y")
                    self.assertEqual(u.length, 5000)
                    self.assertEqual(u.a_side, "top" if u.device == "R1" else "bottom")
                    self.assertEqual(len(u.contacts), 2)
                    self.assertEqual(u.contacts[0], u.contacts[1])
                    self.assertGreater(u.contacts[0], 0)
                    self.assertEqual(u.well, "out")
                    self.assertIsNone(u.over)
                    self.assertFalse(u.dummy)
                xs = [u.body.x0 for u in found]
                self.assertEqual(xs, sorted(xs))

    def test_capacitors(self) -> None:
        """A capacitor's multipliers on one bottom plate, and units on
        bottom plates of their own, are plates of their devices, with the
        conductors above their top plates."""
        for name in PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                block = _capacitors(pdk, ("C1", "t", "b1", 3), ("C2", "t", "b2", 2))
                tech = Tech(pdk)
                devices = {
                    d.name: d.pdk_capacitor for d in block.module.netlist.devices
                }
                placed: list[passives.Drawing | tuple[passives.Drawing, Transform]] = [
                    passives.capacitor(tech, "C1", devices["C1"])
                ]
                for k in range(2):
                    unit = passives.capacitor_unit(tech, "C2", devices["C2"])
                    box = Rect.bounding(s.rect for s in unit.shapes)
                    placed.append((unit, Transform(k * 10000 - box.x0, 20000 - box.y0)))
                found = _units(block, drawn(block, *placed), pdk)
                self.assertEqual(
                    sorted(u.device for u in found), ["C1", "C1", "C1", "C2", "C2"]
                )
                rules = next(c for c in pdk.descriptor.layout.capacitors)
                above = next(
                    c.above
                    for c in pdk.descriptor.layout.cuts
                    if c.name == rules.plate_cut
                )
                for u in found:
                    self.assertEqual(u.kind, "capacitor")
                    self.assertIsNone(u.direction)
                    self.assertIsNone(u.a_side)
                    self.assertEqual((u.width, u.length), (6000, 6000))
                    assert u.over is not None
                    self.assertEqual(u.over[0], above)
                    self.assertNotIn(rules.bottom, u.over)


class ShapesTest(unittest.TestCase):
    """Strips and plates drawn with shapes."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def test_a_strip_along_x_in_an_n_well(self) -> None:
        """Heads left and right of a body make its current run along x;
        an n-well under its centre is its well."""
        block = _resistors(self.pdk, ("R1", "a", "b", 1))
        cell = Cell(block.name)
        cell.add("resistor", Rect(0, 0, 5000, 1000))
        cell.add("poly", Rect(-1000, 0, 0, 1000), "b")
        cell.add("poly", Rect(5000, 0, 6000, 1000), "a")
        cell.add("contact", Rect(-600, 400, -400, 600), "b")
        cell.add("nwell", Rect(-2000, -2000, 8000, 3000), "vdd")
        (u,) = _units(block, cell, self.pdk)
        self.assertEqual((u.direction, u.a_side), ("x", "right"))
        self.assertEqual((u.width, u.length), (1000, 5000))
        self.assertEqual(u.contacts, (1, 0))
        self.assertEqual(u.well, "in")

    def test_dummies_on_one_net(self) -> None:
        """Dummies on one net are told apart by size, and are dummies
        whichever they are."""
        netlist = Netlist()
        for name, length in (("RD1", 5), ("RD2", 6)):
            unit = self.pdk.resistor_class("poly_high").resistor(l=units.um(length))
            netlist.add(name, unit, a="vss", b="vss", body="vss")
        block = netlist.build("dummies", [ground("vss")])
        cell = Cell(block.name)
        strip(cell, 0, "vss", "vss")
        strip(cell, 2000, "vss", "vss", length=6000)
        found = _units(block, cell, self.pdk)
        self.assertEqual([u.device for u in found], ["RD1", "RD2"])
        self.assertTrue(all(u.dummy and u.a_side is None for u in found))

    def test_dummies_of_one_size_pooled(self) -> None:
        """Dummies of one net and one size, as a row's at each end, are a
        pool, which its first stands for, and the pool's units are counted
        together; one of another size is told apart."""
        netlist = Netlist()
        for name, length, multiplier in (("RDL", 5, 1), ("RDR", 5, 2), ("RDX", 6, 1)):
            unit = self.pdk.resistor_class("poly_high").resistor(
                l=units.um(length), multiplier=multiplier
            )
            netlist.add(name, unit, a="vss", b="vss", body="vss")
        block = netlist.build("dummies", [ground("vss")])
        cell = Cell(block.name)
        for k in range(3):
            strip(cell, 2000 * k, "vss", "vss")
        strip(cell, 6000, "vss", "vss", length=6000)
        found = _units(block, cell, self.pdk)
        self.assertEqual([u.device for u in found], ["RDL", "RDL", "RDL", "RDX"])
        cell = Cell(block.name)
        strip(cell, 0, "vss", "vss")
        strip(cell, 6000, "vss", "vss", length=6000)
        with self.assertRaises(UnitError) as raised:
            _units(block, cell, self.pdk)
        self.assertEqual(
            raised.exception.problems,
            [
                f"{block.name}: RDL and RDR have 3 units in the schematic but 1 in "
                "the cell"
            ],
        )

    def test_dummy_plates_turned_by_a_subcell_pool_by_their_own_size(
        self,
    ) -> None:
        """CD1 and CD2, dummies on vss each 5 um wide and 8 um long, pooled
        by their size, drawn upright by a subcell of the block's stick
        diagram, which records them (`Cell.turned`), and flattened into the
        block's cell turned a quarter, mirrored or not: each plate, 8 by 5
        as drawn, is read in its device's own frame, 5 by 8, and found in
        the pool, its drawn size kept for the unit. Without the record, a
        plate drawn 8 by 5 is of no dummy's size."""
        netlist = Netlist()
        unit = self.pdk.capacitor_class("mim").capacitor(w=units.um(5), l=units.um(8))
        for name in ("CD1", "CD2"):
            netlist.add(name, unit, a="vss", b="vss")
        block = netlist.build("dummies", [ground("vss")])
        plates = (Rect(0, 0, 5000, 8000), Rect(7000, 0, 12000, 8000))
        for turn in (Transform(0, 0, 90), Transform(0, 0, 270, True)):
            with self.subTest(turn=turn):
                sub = Cell("dummies/first")
                for rect in plates:
                    sub.add("capm", rect, "vss")
                    sub.add(
                        "m4",
                        Rect(
                            rect.x0 - 600, rect.y0 - 600, rect.x1 + 600, rect.y1 + 600
                        ),
                        "vss",
                    )
                sub.turned = [
                    TurnedDeviceRecord(name, 0, False, (rect,))
                    for name, rect in zip(("CD1", "CD2"), plates)
                ]
                sub.subcell = True
                sub.freeze()
                cell = Cell(block.name)
                cell.place("first", sub).transform = turn
                subcells.flatten(cell, block.module)
                found = _units(block, cell, self.pdk)
                self.assertEqual([u.device for u in found], ["CD1", "CD1"])
                self.assertTrue(all(u.dummy for u in found))
                self.assertEqual(
                    {(u.body.width, u.body.height) for u in found}, {(8000, 5000)}
                )
        bare = Cell(block.name)
        for x in (0, 10000):
            bare.add("capm", Rect(x, 0, x + 8000, 5000), "vss")
            bare.add("m4", Rect(x - 600, -600, x + 8600, 5600), "vss")
        with self.assertRaisesRegex(UnitError, "none of them of its size"):
            _units(block, bare, self.pdk)

    def test_a_plate_recorded_as_another_pools_is_refused(self) -> None:
        """Dummies of two sizes on vss, two pools: CD1, 5 um wide and 8 um
        long, and CE1, 8 by 5. Drawn 8 by 5 each, CD1's turned a quarter and
        CE1's upright: with CD1's plate recorded turned, each is read in its
        own pool; with the record on CE1's plate instead, which would read
        each in the other's pool, the counts alike, the plate that CE1's
        record names is read as CD1's, and refused, naming both."""
        netlist = Netlist()
        mim = self.pdk.capacitor_class("mim")
        netlist.add(
            "CD1", mim.capacitor(w=units.um(5), l=units.um(8)), a="vss", b="vss"
        )
        netlist.add(
            "CE1", mim.capacitor(w=units.um(8), l=units.um(5)), a="vss", b="vss"
        )
        block = netlist.build("dummies", [ground("vss")])
        plates = (Rect(0, 0, 8000, 5000), Rect(10000, 0, 18000, 5000))

        def drawn(device: str, plate: Rect) -> Cell:
            cell = Cell(block.name)
            for rect in plates:
                cell.add("capm", rect, "vss")
                cell.add(
                    "m4",
                    Rect(rect.x0 - 600, rect.y0 - 600, rect.x1 + 600, rect.y1 + 600),
                    "vss",
                )
            cell.turned = [TurnedDeviceRecord(device, 90, False, (plate,))]
            return cell

        found = _units(block, drawn("CD1", plates[0]), self.pdk)
        self.assertEqual([u.device for u in found], ["CD1", "CE1"])
        with self.assertRaisesRegex(
            UnitError,
            r"top plate at .* is CE1's, as the cell records its turn, but is read as "
            "CD1's",
        ):
            _units(block, drawn("CE1", plates[1]), self.pdk)

    def test_a_strip_across_an_n_well_edge(self) -> None:
        """A strip that an n-well's edge crosses is across it, neither in
        it nor out of it, wherever its centre is."""
        block = _resistors(self.pdk, ("R1", "a", "b", 1))
        cell = Cell(block.name)
        strip(cell, 0, "b", "a")
        cell.add("nwell", Rect(-1000, -2000, 3000, 4000), "vdd")
        (u,) = _units(block, cell, self.pdk)
        self.assertEqual(u.well, "across")

    def test_a_placed_block(self) -> None:
        """A placed block's strips are found among its cell's shapes, named
        by its path, where it is in the parent."""
        child = _resistors(self.pdk, ("R1", "a", "b", 1))
        inner = Cell(child.name)
        strip(inner, 0, "b", "a")
        inner.freeze()
        netlist = Netlist()
        netlist.add("X1", child, a="p", b="q", vss="vss")
        parent = netlist.build("parent", [inout("p"), inout("q"), ground("vss")])
        cell = Cell(parent.name)
        cell.place("X1", inner).move(10000, 0)
        (u,) = _units(parent, cell, self.pdk)
        self.assertEqual((u.name, u.module), ("X1/R1", child.name))
        self.assertEqual(u.body, Rect(10000, 0, 11000, 5000))

    def test_errors(self) -> None:
        """Each shape that isn't a unit of one device is named, and so is
        a device with other than its multiplier of units."""
        block = _resistors(
            self.pdk, ("R1", "a", "b", 1), ("R2", "a", "b", 1), ("R3", "c", "d", 2)
        )
        cell = Cell(block.name)
        # Heads at one end alone.
        cell.add("resistor", Rect(0, 0, 1000, 5000))
        cell.add("poly", Rect(0, 5000, 1000, 6000), "c")
        # Heads of two nets at one end.
        strip(cell, 3000, "c", "d")
        cell.add("poly", Rect(3500, -300, 4000, 0), "a")
        # On no resistor's nets.
        strip(cell, 6000, "c", "x")
        # On two resistors' nets, R1's and R2's.
        strip(cell, 9000, "a", "b")
        with self.assertRaises(UnitError) as raised:
            _units(block, cell, self.pdk)
        problems = raised.exception.problems
        self.assertEqual(len(problems), 7, problems)
        self.assertIn("heads on upper end, not on two opposite ends", problems[0])
        self.assertIn("heads of a and c on its lower end", problems[1])
        self.assertIn("(between c and x) is no resistor of the module", problems[2])
        self.assertIn("is R1 or R2, which are on the same nets", problems[3])
        self.assertEqual(
            problems[4:],
            [
                f"{block.name}: R1 has 1 unit in the schematic but 0 in the cell",
                f"{block.name}: R2 has 1 unit in the schematic but 0 in the cell",
                f"{block.name}: R3 has 2 units in the schematic but 0 in the cell",
            ],
        )

    def test_plate_errors(self) -> None:
        """A top plate without a bottom plate, over two, or on no
        capacitor's nets or on two's, is named."""
        block = _capacitors(
            self.pdk, ("C1", "t", "b", 1), ("C2", "t", "b", 1), ("C3", "t", "c", 1)
        )
        cell = Cell(block.name)
        cell.add("capm", Rect(0, 0, 6000, 6000), "t")
        plate(cell, 10000, 0, "t", "b")
        cell.add("m4", Rect(9000, 3000, 12000, 7000), "c")
        plate(cell, 20000, 0, "t", "x")
        plate(cell, 30000, 0, "t", "b")
        with self.assertRaises(UnitError) as raised:
            _units(block, cell, self.pdk)
        problems = raised.exception.problems
        self.assertIn("of t at (0, 0)-(6, 6) um is over no m4 of a net", problems[0])
        self.assertIn("is over b and c m4 of a net, its bottom plate", problems[1])
        self.assertIn("(from t to x) is no capacitor of the module", problems[2])
        self.assertIn("is C1 or C2, which are on the same nets", problems[3])
        self.assertEqual(len(problems), 7, problems)


class RecordTest(unittest.TestCase):
    """Units that their cells record, each with its device
    (`Cell.passives`), carried where each cell stands."""

    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")

    def test_parallel_resistors_recorded_in_a_nested_block(self) -> None:
        """R1 and R2 in parallel, R2 the other way round, each a strip
        that their block's cell records, placed in a block that a parent
        places by each of the eight turns and mirrors: each strip is its
        recorded device's where the placements compose to put it, its
        terminal a on the side of its own device's a, where `placed` moves
        the record. Without the record, the strips are refused as parallel
        resistors'."""
        child = _resistors(self.pdk, ("R1", "a", "b", 1), ("R2", "b", "a", 1))
        bodies = {"R1": Rect(0, 0, 1000, 5000), "R2": Rect(3000, 0, 4000, 5000)}

        def drawn(recorded: bool) -> Cell:
            cell = Cell(child.name)
            for rect in bodies.values():
                strip(cell, rect.x0, "a", "b")
            if recorded:
                cell.passives = [PassiveUnitRecord(d, r) for d, r in bodies.items()]
            cell.freeze()
            return cell

        netlist = Netlist()
        netlist.add("X2", child, a="p", b="q", vss="vss")
        middle = netlist.build("middle", [inout("p"), inout("q"), ground("vss")])
        netlist = Netlist()
        netlist.add("X1", middle, p="p", q="q", vss="vss")
        top = netlist.build("top", [inout("p"), inout("q"), ground("vss")])
        inner = Transform(3000, 7000)
        for rotation in (0, 90, 180, 270):
            for mirror in (False, True):
                outer = Transform(-20000, 9000, rotation, mirror)
                with self.subTest(rotation=rotation, mirror=mirror):
                    held = Cell(middle.name)
                    held.place("X2", drawn(True)).transform = inner
                    held.freeze()
                    cell = Cell(top.name)
                    cell.place("X1", held).transform = outer
                    found = _units(top, cell, self.pdk)
                    moved = inner.then(outer)
                    self.assertEqual(
                        {(u.name, u.body) for u in found},
                        {(f"X1/X2/{d}", moved.rect(r)) for d, r in bodies.items()},
                    )
                    sides = {u.device: u.a_side for u in found}
                    self.assertNotEqual(sides["R1"], sides["R2"])
                    (at,) = [p for p in placed(cell)[0] if p[0] == "X1/X2"]
                    self.assertEqual(
                        sorted(at[4]),
                        sorted(
                            ((u.body.x0, u.body.y0, u.body.x1, u.body.y1), u.device)
                            for u in found
                        ),
                    )
        held = Cell(middle.name)
        held.place("X2", drawn(False)).transform = inner
        held.freeze()
        cell = Cell(top.name)
        cell.place("X1", held)
        with self.assertRaisesRegex(
            UnitError, "is R1 or R2, which are on the same nets"
        ):
            _units(top, cell, self.pdk)

    def test_rectangular_plates_recorded_and_turned_by_a_subcell(self) -> None:
        """C1 and C2 in parallel, each 5 um wide and 8 um long, drawn
        upright by a subcell of the block's stick diagram, which records
        each plate with its device and its turn, flattened into the block's
        cell turned a quarter, mirrored or not: each plate is its recorded
        device's, read 5 by 8 in its own frame, standing 8 by 5. Without
        the record of the units, the nets can't tell them apart."""
        netlist = Netlist()
        unit = self.pdk.capacitor_class("mim").capacitor(w=units.um(5), l=units.um(8))
        for name in ("C1", "C2"):
            netlist.add(name, unit, a="t", b="b")
        block = netlist.build("pair", [inout("t"), inout("b")])
        plates = {"C1": Rect(0, 0, 5000, 8000), "C2": Rect(7000, 0, 12000, 8000)}

        def flattened(turn: Transform, recorded: bool) -> Cell:
            sub = Cell("pair/first")
            for rect in plates.values():
                plate(sub, rect.x0, rect.y0, "t", "b", rect.width, rect.height)
            sub.turned = [
                TurnedDeviceRecord(name, 0, False, (rect,))
                for name, rect in plates.items()
            ]
            if recorded:
                sub.passives = [PassiveUnitRecord(d, r) for d, r in plates.items()]
            sub.subcell = True
            sub.freeze()
            cell = Cell(block.name)
            cell.place("first", sub).transform = turn
            subcells.flatten(cell, block.module)
            return cell

        for turn in (Transform(0, 0, 90), Transform(0, 0, 270, True)):
            with self.subTest(turn=turn):
                found = _units(block, flattened(turn, True), self.pdk)
                self.assertEqual(
                    {(u.device, u.body) for u in found},
                    {(d, turn.rect(r)) for d, r in plates.items()},
                )
                self.assertEqual(
                    {(u.body.width, u.body.height) for u in found}, {(8000, 5000)}
                )
                with self.assertRaisesRegex(
                    UnitError, "is C1 or C2, which are on the same nets"
                ):
                    _units(block, flattened(turn, False), self.pdk)


class NamesTest(unittest.TestCase):
    def test_names_that_arent_utf8_are_refused(self) -> None:
        """An instance path, placed child name, or top cell name with a lone
        surrogate is refused plainly as not UTF-8 where it crosses to Rust."""
        pdk = pdk_testing.load("gf180mcuD")
        block = _resistors(pdk, ("R1", "a", "b", 1))
        # Non-UTF-8 placement path with a valid child name.
        valid_child = Cell("child")
        valid_child.freeze()
        bad_path = Cell(block.name)
        bad_path.place("X\udfff", valid_child)
        with self.assertRaises(UnicodeEncodeError) as raised:
            _units(block, bad_path, pdk)
        self.assertEqual(
            str(raised.exception),
            "'utf-8' codec can't encode character '\\udfff' in position 1: surrogates not allowed",
        )
        # Non-UTF-8 placed child name with a valid placement path.
        bad_child = Cell("\ud800")
        bad_child.freeze()
        valid_path = Cell(block.name)
        valid_path.place("X", bad_child)
        with self.assertRaises(UnicodeEncodeError) as raised:
            _units(block, valid_path, pdk)
        self.assertEqual(
            str(raised.exception),
            "'utf-8' codec can't encode character '\\ud800' in position 0: surrogates not allowed",
        )
        # Even the top cell's own name is refused as not UTF-8 when placed is empty.
        top = Cell.from_gds("top\ud800", b"", ())
        with self.assertRaises(UnicodeEncodeError) as raised:
            _units(block, top, pdk)
        self.assertEqual(
            str(raised.exception),
            "'utf-8' codec can't encode character '\\ud800' in position 3: surrogates not allowed",
        )


if __name__ == "__main__":
    unittest.main()
