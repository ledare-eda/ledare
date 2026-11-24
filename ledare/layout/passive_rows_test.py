"""What the layout makes of rows of passives (`Layout.place_rows`), with no
routing: a resistor's or a capacitor's row draws its device once, the
schematic's pairs of them are mirrored, a mirrored pair of resistors is
turned by the nets at its ends, a capacitor's row moves with the rows
placed again, and `clear` keeps rows of transistors clear, not of passives.
On blocks of the test's own, as the pictures' terminals_test and
capacitor_terminals_test held them (stick_blocks.md, 7e5).

The rows are stick diagrams of rows alone (testdata/passive_rows_*.stk),
placed as the drawing step places them (`case_drawing.rows`), whose
refusals are the rows' placement's, at the diagram's lines. A resistor
turned over (`flipped`) and a passive drawn by `Layout.resistors` or
`Layout.capacitor` beside a row of it are `Layout`'s own Python API, which a
diagram can't write, and their tests go with that API."""

from __future__ import annotations

import sys
import unittest

from ledare import units
from ledare.layout import capacitor_case
from ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    capacitors,
    clear,
    resistors,
)
from ledare.layout.stick.cases import case_drawing, fixture_goldens
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.pdk import pdk as pdks
from ledare.schematic.intents import Mirrored, Symmetric
from ledare.schematic.schematic import (
    Block,
    Netlist,
    ground,
    inout,
    inp,
    out,
    supply,
)

_PDKS = ("gf180mcuD", "sky130A")


def _pair(pdk: pdks.Pdk, *, paired: bool = True) -> Block:
    """A differential pair of two fingers each, its drains loaded by two
    unit resistors 5 um long from vdd, the schematic's pairs where
    ``paired``; without, a symmetric circuit whose layout that mirrors them
    asks for them to be declared."""
    core = pdk.device_class("core")
    device = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
    load = pdk.resistor_class("poly_high").resistor(l=units.um(5))
    netlist = Netlist()
    netlist.add("M1", device, d="outn", g="inp", s="tail", b="vss")
    netlist.add("M2", device, d="outp", g="inn", s="tail", b="vss")
    netlist.add("R1", load, a="vdd", b="outn", body="vss")
    netlist.add("R2", load, a="vdd", b="outp", body="vss")
    if paired:
        netlist.add_intents(Symmetric(("M1", "M2")), Symmetric(("R1", "R2")))
    return netlist.build(
        "resistor_pair" if paired else "unpaired",
        [
            supply("vdd"),
            inp("inp"),
            inp("inn"),
            out("outp"),
            out("outn"),
            inout("tail"),
            ground("vss"),
        ],
    )


def _pair_rows(layout: Layout) -> NativeRows:
    return case_drawing.rows(layout, "passive_rows_pair.stk")


def _chain(pdk: pdks.Pdk) -> Block:
    """Four unit resistors 2 um long in a chain from vin to vss."""
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(2))
    nets = ["vin", "top1", "out", "bottom1", "vss"]
    netlist = Netlist()
    for k, (a, b) in enumerate(zip(nets, nets[1:], strict=False)):
        netlist.add(f"R{k}", unit, a=a, b=b, body="vss")
    return netlist.build("resistor_chain", [inp("vin"), out("out"), ground("vss")])


def _written_round(pdk: pdks.Pdk) -> Block:
    """A symmetric pair of resistors whose ends the schematic writes the
    other way round, as a resistor's ends may be in a symmetry: R2's a is
    on outp where R1's is on vdd."""
    one = pdk.resistor_class("poly_high").resistor(l=2000)
    netlist = Netlist()
    netlist.add("R1", one, a="vdd", b="outn", body="vss")
    netlist.add("R2", one, a="outp", b="vdd", body="vss")
    netlist.add_intents(Symmetric(("R1", "R2")))
    return netlist.build(
        "written_round",
        [inout("outp"), inout("outn"), supply("vdd"), ground("vss")],
    )


def _mirrored_loads(pdk: pdks.Pdk) -> Block:
    """A current mirror's resistor loads, mirrored to match them in a
    circuit that isn't symmetric: x, the diode's drain, and out have no
    mirror image, vdd is its own."""
    core_class = pdk.device_class("core")
    device = core_class.nmos(w=2000, l=core_class.min_length_nm)
    one = pdk.resistor_class("poly_high").resistor(l=2000)
    netlist = Netlist()
    netlist.add("M1", device, d="x", g="x", s="vss", b="vss")
    netlist.add("M2", device, d="out", g="x", s="vss", b="vss")
    netlist.add("R1", one, a="vdd", b="x", body="vss")
    netlist.add("R2", one, a="vdd", b="out", body="vss")
    netlist.add_intents(Mirrored(("M1", "M2")), Mirrored(("R1", "R2")))
    return netlist.build("mirrored_loads", [out("out"), supply("vdd"), ground("vss")])


def _paired_capacitors(pdk: pdks.Pdk, capacitors: bool = True) -> Block:
    """A pair of transistors, with two capacitors from their drains, x and
    y, to ground, which the schematic pairs too; or, if not `capacitors`,
    one capacitor between the drains, C1, its own mirror image."""
    core = pdk.device_class("core")
    device = core.nmos(w=units.um(2), l=core.min_length_nm)
    cap = pdk.capacitor_class("mim").capacitor(w=units.um(6), l=units.um(5))
    netlist = Netlist()
    netlist.add("M1", device, d="x", g="i1", s="g", b="g")
    netlist.add("M2", device, d="y", g="i2", s="g", b="g")
    netlist.add_intents(Symmetric(("M1", "M2")))
    if capacitors:
        netlist.add("C1", cap, a="x", b="g")
        netlist.add("C2", cap, a="y", b="g")
        netlist.add_intents(Symmetric(("C1", "C2")))
    else:
        netlist.add("C1", cap, a="x", b="y")
    return netlist.build(
        "paired", [inout("x"), inout("y"), inout("i1"), inout("i2"), ground("g")]
    )


class ResistorRowsTest(unittest.TestCase):
    def test_a_mirrored_pair_is_turned_by_its_nets(self) -> None:
        # A resistor's ends are either way round in the circuit's symmetry,
        # so its mirror image is turned by the nets at its ends, not by
        # their letters.
        pdk = pdks.load("gf180mcuD")
        layout = Layout(_written_round(pdk), pdk)
        with self.assertRaisesRegex(
            LayoutError,
            "R1 and R2 are mirror images, but R1's top is on vdd and R2's on "
            r"outp, which isn't vdd's mirror image, vdd: turn R2 over \(name it "
            r"in flipped\), or R1",
        ):
            case_drawing.rows(layout, "passive_rows_loads.stk")
        # Turned over, which `Layout`'s own API alone writes.
        for flipped in (("R2",), ("R1",)):
            with self.subTest(flipped=flipped):
                layout = Layout(_written_round(pdk), pdk)
                layout.place_rows(resistors("R1 | R2", name="loads", flipped=flipped))
        # A mirrored pair's nets that have a mirror image face it: vdd its
        # own, where x and out, which have none, may stand anywhere.
        layout = Layout(_mirrored_loads(pdk), pdk)
        case_drawing.rows(layout, "passive_rows_loads.stk")
        layout = Layout(_mirrored_loads(pdk), pdk)
        with self.assertRaisesRegex(
            LayoutError,
            "R1's top is on vdd and R2's on out, which isn't vdd's mirror image, "
            r"vdd: turn R2 over \(leave it out of flipped\), or R1",
        ):
            layout.place_rows(resistors("R1 | R2", name="loads", flipped=("R2",)))

    def test_a_resistor_is_drawn_once(self) -> None:
        pdk = pdks.load("gf180mcuD")
        layout = Layout(_chain(pdk), pdk)
        layout.resistors("R1")
        with self.assertRaisesRegex(LayoutError, "R1 is drawn more than once"):
            layout.place_rows(resistors("R0 R1 R2 R3", name="chain"))
        layout = Layout(_chain(pdk), pdk)
        layout.place_rows(resistors("R0 R1 R2 R3", name="chain"))
        with self.assertRaisesRegex(LayoutError, "R1 is drawn more than once"):
            layout.resistors("R1")

    def test_the_schematics_pairs_are_mirrored(self) -> None:
        # Whether or not another row has an axis: a row of resistors names
        # each once, so one without an axis mirrors no pair.
        pdk = pdks.load("gf180mcuD")
        for pair_row in ("M1 | M2", "M1 M2"):
            with self.subTest(pair_row=pair_row):
                layout = Layout(_pair(pdk), pdk)
                with self.assertRaisesRegex(
                    LayoutError,
                    r"resistors\('R1 R2', name='loads'\): the schematic pairs R1 "
                    "with R2, but R1 is in no row with an axis",
                ) as raised:
                    case_drawing.rows(
                        layout,
                        "passive_rows_unaxed.stk",
                        CaseParameters(pattern=pair_row),
                    )
                # Where no row has an axis, the pair of transistors isn't
                # checked.
                if pair_row == "M1 M2":
                    self.assertNotIn("M1", str(raised.exception))

    def test_a_mirrored_pair_is_declared(self) -> None:
        pdk = pdks.load("gf180mcuD")
        layout = Layout(_pair(pdk, paired=False), pdk)
        with self.assertRaisesRegex(
            LayoutError,
            r"the rows mirror \(M1, M2\), which with \(R1, R2\) is a symmetry|"
            r"the rows mirror \(M1, M2\), \(R1, R2\), which is a symmetry",
        ):
            _pair_rows(layout)

    def test_clear_keeps_rows_of_transistors_clear(self) -> None:
        pdk = pdks.load("gf180mcuD")
        layout = Layout(_pair(pdk), pdk)
        _pair_rows(layout)
        with self.assertRaisesRegex(LayoutError, "loads is a row of resistors"):
            layout.state(clear("loads", "pair"))


class CapacitorRowsTest(unittest.TestCase):
    def test_a_capacitor_is_drawn_once(self) -> None:
        pdk = pdks.load("gf180mcuD")
        layout = Layout(capacitor_case.over(pdk), pdk)
        layout.capacitor("CC")
        with self.assertRaisesRegex(LayoutError, "CC is drawn more than once"):
            layout.place_rows(capacitors("CC", name="cc", contacts="left"))
        layout = Layout(capacitor_case.over(pdk), pdk)
        layout.place_rows(capacitors("CC", name="cc", contacts="left"))
        self.assertEqual(layout.drawn, {"CC": 1})
        with self.assertRaisesRegex(LayoutError, "CC is drawn more than once"):
            layout.capacitor("CC")

    def test_a_capacitor_row_moves_with_the_rows_placed_again(self) -> None:
        # Where a lowering widens a gap, the rows are placed again, the
        # capacitor's row with them: its shapes, terminals and bound move
        # up by as much, and its own space stays.
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                pdk = pdks.load(pdk_name)
                layout = Layout(capacitor_case.over(pdk), pdk)
                native = capacitor_case.place(layout)
                placed = native.rows[0].envelope.y0 - native.rows[1].envelope.y1
                moved = layout._widened((placed + 1000,))
                by = moved.rows[0].offset - native.rows[0].offset
                self.assertEqual(by, 1000)
                self.assertEqual(moved.rows[1].offset, native.rows[1].offset)
                for name in ("cc.CC.a", "cc.CC.b"):
                    self.assertEqual(
                        moved.pins[name].rect, native.pins[name].rect.moved(0, by)
                    )
                self.assertEqual(
                    moved.objects["row.cc"], native.objects["row.cc"].moved(0, by)
                )
                self.assertEqual(moved.object_spaces, native.object_spaces)

    def test_the_schematics_pairs_are_mirrored(self) -> None:
        # A row of one capacitor has no axis, so a capacitor that the
        # schematic pairs can't be drawn in one, whether or not another row
        # has an axis; without one, the pair of transistors in a row without
        # an axis isn't checked, beside a capacitor that the schematic
        # doesn't pair.
        pdk = pdks.load("gf180mcuD")

        def placed(pair_row: str) -> None:
            case_drawing.rows(
                Layout(_paired_capacitors(pdk), pdk),
                "passive_rows_capacitors.stk",
                CaseParameters(pattern=pair_row),
            )

        for pair_row in ("M1 | M2", "M1 M2"):
            with self.subTest(pair_row=pair_row):
                with self.assertRaisesRegex(
                    LayoutError,
                    r"capacitors\('C1', name='c1', contacts='left'\): the "
                    "schematic pairs C1 with C2, but a row of a capacitor has no "
                    "axis: draw paired capacitors with Layout.capacitor",
                ) as raised:
                    placed(pair_row)
                if pair_row == "M1 M2":
                    self.assertNotIn("M1", str(raised.exception))
        case_drawing.rows(
            Layout(_paired_capacitors(pdk, capacitors=False), pdk),
            "passive_rows_capacitor.stk",
        )

    def test_clear_keeps_rows_of_transistors_clear(self) -> None:
        pdk = pdks.load("gf180mcuD")
        layout = Layout(capacitor_case.over(pdk), pdk)
        capacitor_case.place(layout)
        with self.assertRaisesRegex(
            LayoutError, "cc is a row of a capacitor; it keeps"
        ):
            layout.state(clear("cc"))


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    unittest.main(argv=[sys.argv[0], *rest])
