"""`Layout.place_declarations`: the rows of a `ledare.rows.Declarations`
message, placed as `place_rows` and `place_frames` place what a layout
writes in Python. Each case writes rows in Python, records the message of
the request that they make of the rows' placement (rows/declared.py), and
places that message on a fresh layout of the same block: the request that
it makes is the same, every field and every source, and so are the rows
placed and what they draw. A message with a diagram's sources names them
in the rows' errors, and an item that is no declaration is refused."""

from __future__ import annotations

import unittest
from collections.abc import Callable

from ledare import units
from ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    at_least,
    capacitors,
    frame,
    resistors,
    ring,
    row,
    tap,
)
from ledare.layout.rows import declarations_pb2
from ledare.layout.rows.declared import captured
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.intents import Mirrored, ParasiticSymmetry
from ledare.schematic.schematic import (
    Block,
    Netlist,
    bias,
    ground,
    inp,
    out,
    supply,
)

Declarations = declarations_pb2.Declarations


def block(pdk: pdk_lib.Pdk) -> Block:
    """A differential pair M1, M2 on a tail M0, its diode loads M3, M4, two
    resistors R1, R2 from the outputs to mid and a MIM capacitor C1 from
    outp to vss, at the PDK's devices, each pair mirror images."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=units.um(2), l=units.nm(500), fingers=2)
    pmos = core.pmos(w=units.um(2), l=units.nm(500), fingers=2)
    netlist = Netlist()
    netlist.add("M0", nmos, d="tail", g="bias", s="vss", b="vss")
    netlist.add("M1", nmos, d="outn", g="inp", s="tail", b="vss")
    netlist.add("M2", nmos, d="outp", g="inn", s="tail", b="vss")
    netlist.add("M3", pmos, d="outn", g="outn", s="vdd", b="vdd")
    netlist.add("M4", pmos, d="outp", g="outp", s="vdd", b="vdd")
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(2))
    netlist.add("R1", unit, a="outp", b="mid", body="vss")
    netlist.add("R2", unit, a="outn", b="mid", body="vss")
    cap = pdk.capacitor_class("mim").capacitor(w=units.um(5), l=units.um(5))
    netlist.add("C1", cap, a="outp", b="vss")
    for pair in (("M1", "M2"), ("M3", "M4"), ("R1", "R2")):
        netlist.add_intents(Mirrored(pair), ParasiticSymmetry())
    return netlist.build(
        "place_declarations",
        [
            inp("inp"),
            inp("inn"),
            bias("bias"),
            out("outp"),
            out("outn"),
            out("mid"),
            supply("vdd"),
            ground("vss"),
        ],
    )


def _one_frame(layout: Layout) -> NativeRows:
    return layout.place_rows(
        tap("vdd", name="top", rail_width=1000),
        row("M3 | M4", name="load", sd="up", dummies=1, butted=True),
        row("M1 | M2", name="pair", sd="down"),
        row("M0", name="tail", sd="up"),
        tap("vss", name="ground", contact_rows=2),
        gaps=[at_least(500), 2000, at_least(0), at_least(0)],
    )


def _ring(layout: Layout) -> NativeRows:
    return layout.place_rows(
        tap("vdd", name="top"),
        row("M3 M4", name="load", sd="up"),
        *ring(
            tap("vss", name="ringtop"),
            row("M1 ~ M2", name="pair", sd="down"),
            row("M0", name="tail", sd="up"),
            tap("vss", name="ringbottom"),
            name="guard",
        ),
    )


def _frames(layout: Layout) -> NativeRows:
    return layout.place_frames(
        frame(
            "core",
            row("M1 | M2", name="pair", sd="up"),
            row("M0", name="tail", sd="up"),
            tap("vss", name="ground"),
            gaps=[1000, at_least(200)],
        ),
        frame("loads", resistors("R1 | R2", name="loads", flipped=("R1", "R2"))),
        gaps=[at_least(400)],
        align=("ground", "loads"),
    )


def _top(layout: Layout) -> NativeRows:
    return layout.place_frames(
        frame("core", row("M1 | M2", name="pair", sd="up"), tap("vss", name="ground")),
        frame("chain", resistors("R1 | R2", name="chain")),
        frame("cc", capacitors("C1", name="cc", contacts="left")),
        gaps=[at_least(0), 3000],
        align="top",
    )


CASES: dict[str, Callable[[Layout], NativeRows]] = {
    "one frame, its gaps, a rail's width, dummies, butted, contact rows": _one_frame,
    "a ring and a mark": _ring,
    "frames, their gaps, a mirrored row of resistors and rails aligned": _frames,
    "frames aligned at their tops, a capacitor and a pinned gap": _top,
}


def _placed(
    pdk: pdk_lib.Pdk, place: Callable[[Layout], NativeRows]
) -> tuple[Layout, NativeRows, Declarations]:
    layout = Layout(block(pdk), pdk)
    with captured(stop=False) as made:
        native = place(layout)
    (declarations,) = made
    return layout, native, declarations


class PlaceDeclarationsTest(unittest.TestCase):
    # The whole difference between two messages.
    maxDiff = None

    def test_places_a_message_as_python_places_its_rows(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            pdk = pdk_lib.load(name)
            for case, place in CASES.items():
                with self.subTest(pdk=name, case=case):
                    python, native, declarations = _placed(pdk, place)
                    again, placed, redeclared = _placed(
                        pdk,
                        lambda layout: layout.place_declarations(declarations),
                    )
                    self.assertEqual(
                        redeclared.SerializeToString(deterministic=True),
                        declarations.SerializeToString(deterministic=True),
                        f"{redeclared}\n{declarations}",
                    )
                    self.assertEqual(placed.rows, native.rows)
                    self.assertEqual(placed.frames, native.frames)
                    self.assertEqual(placed.pins, native.pins)
                    self.assertEqual(placed.objects, native.objects)
                    self.assertEqual(again.cell.shapes, python.cell.shapes)
                    self.assertEqual(again.describe(), python.describe())

    def test_the_rows_errors_name_the_messages_sources(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        _, _, declarations = _placed(pdk, _one_frame)
        load = declarations.frames[0].rows[1].transistors
        load.source = "example.stk:12"
        load.sd.str = "sideways"
        layout = Layout(block(pdk), pdk)
        with self.assertRaisesRegex(LayoutError, "sd is 'sideways'"):
            layout.place_declarations(declarations)
        load.sd.str = "up"
        # M5 is no device of the block's, which the rows' placement refuses
        # at the row's source.
        load.left[:] = ["M5"]
        del load.right.names[:]
        load.right.names.append("M4")
        with self.assertRaisesRegex(LayoutError, "example.stk:12"):
            layout.place_declarations(declarations)

    def test_an_item_that_is_no_declaration_is_refused(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        _, _, declarations = _placed(pdk, _top)
        declarations.frames[1].rows.add().other.str = "extra"
        layout = Layout(block(pdk), pdk)
        with self.assertRaisesRegex(
            LayoutError, r"frame 'chain'\'s rows\[1\] is no row's declaration"
        ):
            layout.place_declarations(declarations)

    def test_a_row_of_cells_is_refused_as_a_layout_doesnt_draw_one_yet(self) -> None:
        # The rows' placement places a row of cells, but a layout doesn't
        # place its cells in its own (proposals/stick_hierarchy.md, step 5).
        pdk = pdk_lib.load("sky130A")
        _, _, declarations = _placed(pdk, _one_frame)
        cells = declarations.frames[0].rows.add().instances
        cells.left.append("X1")
        cells.name.str = "stages"
        cells.source = "example.stk:20"
        layout = Layout(block(pdk), pdk)
        with self.assertRaisesRegex(
            LayoutError,
            r"example\.stk:20: instances\('X1', name='stages'\): a layout doesn't "
            "draw a row of cells yet",
        ):
            layout.place_declarations(declarations)


if __name__ == "__main__":
    unittest.main()
