"""Capacitor rows among native rows, routed from pictures through their
terminals' labels (capacitor_cases.py), pass DRC and LVS on a PDK; and,
on a PDK that asks for a substrate tie between a large fill exclusion and
a channel near it, the guarded case's rows with their tap row below the
input, not between it and its large capacitor, are refused by
`Layout.finish`, as the PDK's DRC finds them (intervening_rows.py).

Usage: capacitors_check_test.py <pdk> <magic rlocation> <netgen rlocation>
"""

from __future__ import annotations

import os
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.ledare import units, units_pb2
from ic.ledare.layout import drc_check, dummies, gds, lvs_check
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    capacitors,
    frame,
    resistors,
    ring,
    row,
    tap,
)
from ic.ledare.layout.routing.pictures import draw, expand, parse
from ic.ledare.layout.routing.pictures.capacitor_cases import (
    CASES,
    GUARDED,
    UNGUARDED_ROWS,
    Case,
    guarded,
    guarded_input,
    guarded_input_layout,
)
from ic.ledare.layout.routing.renaming import drawn, fingerprints
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.schematic import Block, Netlist, generator, ground, inp, out

PDK = MAGIC = NETGEN = ""


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


class CapacitorsCheckTest(unittest.TestCase):
    def test_pictures_are_kept_formatted(self) -> None:
        for name, case in {**CASES, "guarded": GUARDED}.items():
            if PDK not in case.texts:
                continue
            with self.subTest(case=name):
                text = case.texts[PDK]
                source = textwrap.dedent(text).strip("\n") + "\n"
                self.assertEqual(parse(text).formatted(), source)

    def test_capacitor_rows_pass_drc_and_lvs(self) -> None:
        pdk = pdks.load(PDK)
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        drawn = dict(CASES)
        if PDK in GUARDED.texts:
            drawn["guarded"] = GUARDED
        for name, case in drawn.items():
            with self.subTest(case=name):
                block = case.block(pdk)
                layout = Layout(block, pdk)
                native = case.place(layout)
                expansion = expand(case.routing(PDK), native, name=name)
                draw(layout, expansion, native)
                cell = layout.finish()
                directory = root / name
                directory.mkdir(parents=True, exist_ok=True)
                drawing = directory / "layout.gds"
                gds.write(cell, Tech(pdk), drawing)
                drc = drc_check.drc_report(pdk, drawing, directory / "drc")
                self.assertEqual(drc.violations, 0, drc)
                spice = directory / "schematic.spice"
                spice.write_text(
                    dummies.netlist(
                        block.package, dummies.by_module(cell), pdk.descriptor
                    )
                )
                lvs = lvs_check.lvs_report(
                    runfile(MAGIC),
                    runfile(NETGEN),
                    pdk,
                    drawing,
                    spice,
                    directory / "lvs",
                )
                self.assertTrue(lvs.netlists_match and lvs.properties_match, lvs)

    def test_a_channel_without_its_tie_is_refused_as_drc_finds_it(self) -> None:
        """With the tap row below the input, its channels stand within
        20 um of the 85 um capacitor's fill exclusion with no tie between
        them: `finish` names each, and the PDK's DRC, on the rows as placed,
        finds them (DCF.11b); with it between them, the guarded case passes
        DRC and LVS above."""
        pdk = pdks.load(PDK)
        rules = pdk.descriptor.layout.intervening_rows
        layout = Layout(guarded(pdk), pdk)
        layout.place_rows(*UNGUARDED_ROWS)
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        directory = root / "unguarded"
        directory.mkdir(parents=True, exist_ok=True)
        drawing = directory / "layout.gds"
        gds.write(layout.cell, Tech(pdk), drawing)
        drc = drc_check.drc_report(pdk, drawing, directory / "drc")
        found = {rule.name: rule.violations for rule in drc.rules}
        with self.assertRaises(LayoutError) as refused:
            layout.finish()
        named = [
            line for line in str(refused.exception).splitlines() if "DCF.11b" in line
        ]
        if not rules.markers:
            self.assertEqual((named, found.get("DCF.11b", 0)), ([], 0))
            return
        self.assertTrue(named)
        self.assertTrue(all("in row 'nmos'," in n for n in named), named)
        self.assertTrue(all('state tap("vss") between them' in n for n in named))
        self.assertGreater(found.get("DCF.11b", 0), 0, drc)

    def _verdicts(self, name: str, layout: Layout) -> tuple[list[str], int]:
        """`finish`'s lines of DCF.11b on `layout`, which it may refuse for
        the opens of rows unrouted, and the PDK's DRC's count of it on the
        cell as drawn before `finish`."""
        pdk = layout.pdk
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        directory = root / name
        directory.mkdir(parents=True, exist_ok=True)
        drawing = directory / "layout.gds"
        gds.write(layout.cell, Tech(pdk), drawing)
        drc = drc_check.drc_report(pdk, drawing, directory / "drc")
        found = {rule.name: rule.violations for rule in drc.rules}
        try:
            layout.finish()
            named: list[str] = []
        except LayoutError as refused:
            named = [line for line in str(refused).splitlines() if "DCF.11b" in line]
        return named, found.get("DCF.11b", 0)

    def test_finish_agrees_with_the_drc_of_each_tie(self) -> None:
        """Beside the 85 um capacitor, `finish` refuses what the PDK's DRC
        finds of DCF.11b and takes what it doesn't: a guard ring's column
        between the capacitor and the input's frame beside it, and a
        resistor row's own tap between the capacitor and the input, are
        rows; the input's butted taps at its row's ends, and tap rows above
        and below it beside the capacitor, aren't."""
        pdk = pdks.load(PDK)
        if not pdk.descriptor.layout.intervening_rows.markers:
            return
        cap = capacitors("CC", name="cc", contacts="left")
        cases = {
            "butted": (
                False,
                lambda layout: layout.place_rows(
                    cap,
                    row("MN", name="input", sd="down", butted=True),
                    tap("vss", name="ground"),
                ),
            ),
            "resistor_tap": (
                True,
                lambda layout: layout.place_rows(
                    cap,
                    resistors("RB", name="rb"),
                    row("MN", name="input", sd="down"),
                    tap("vss", name="ground"),
                ),
            ),
            "ring_column": (
                True,
                lambda layout: layout.place_frames(
                    frame("left", cap),
                    frame(
                        "right",
                        *ring(
                            tap("vss", name="ringtop"),
                            row("MN", name="input", sd="down"),
                            tap("vss", name="ringbottom"),
                            name="guard",
                        ),
                    ),
                    align="bottom",
                ),
            ),
            "taps_beside": (
                False,
                lambda layout: layout.place_frames(
                    frame("left", cap),
                    frame(
                        "right",
                        tap("vss", name="top"),
                        row("MN", name="input", sd="down"),
                        tap("vss", name="ground"),
                    ),
                    align="bottom",
                ),
            ),
        }
        for name, (tied, place) in cases.items():
            with self.subTest(case=name):
                layout = Layout(_with_resistor(pdk), pdk)
                place(layout)
                named, found = self._verdicts(name, layout)
                self.assertEqual((not named, found == 0), (tied, tied), (named, found))
                if name == "taps_beside":
                    self.assertTrue(all("a guard ring" in n for n in named), named)

    def test_a_child_with_transistors_under_a_stated_exclusion(self) -> None:
        """The guarded case placed as a child, stated fill-excluded: its
        transistors stand wholly inside the exclusion over it, whose edges
        none of theirs face, so `finish` takes it, and DRC finds no
        DCF.11b."""
        pdk = pdks.load(PDK)
        if PDK not in GUARDED.texts:
            return
        layout = Layout(excluded_child(units.um(85), pdk), pdk)
        x1 = layout.instance("X1", guarded_input_layout)
        for pin in x1.pins():
            layout.add(pin.layer, pin.rect, pin.net)
            layout.pin(pin.net, pin.layer, pin.rect)
        layout.exclude_fill("X1", why="a test of a child's transistors under it")
        cell: Cell = layout.finish()
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        directory = root / "excluded_child"
        directory.mkdir(parents=True, exist_ok=True)
        drawing = directory / "layout.gds"
        gds.write(cell, Tech(pdk), drawing)
        drc = drc_check.drc_report(pdk, drawing, directory / "drc")
        self.assertEqual({r.name for r in drc.rules} & {"DCF.11b"}, set(), drc)

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws each case's graph the same whatever its objects
        # are called (ic/ledare/layout/routing/renaming.py), the capacitor
        # row's own space among them.
        pdk = pdks.load(PDK)
        for name, case in CASES.items():

            def placed(case: Case = case) -> tuple[Layout, NativeRows]:
                layout = Layout(case.block(pdk), pdk)
                return layout, case.place(layout)

            with self.subTest(case=name):
                layout, native = placed()
                expansion = expand(case.routing(PDK), native, name=name)
                first, renamed = fingerprints(placed, drawn(layout, expansion, native))
                self.assertEqual(renamed, first)


def _with_resistor(pdk: pdks.Pdk) -> Block:
    """The guarded case's input and capacitor, 85 um square, and a resistor
    RB of poly_high 4 um long from out to vss, its body vss."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "MN",
        core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2),
        d="out",
        g="inp",
        s="vss",
        b="vss",
    )
    cap = pdk.capacitor_class("mim").capacitor(w=units.um(85), l=units.um(85))
    netlist.add("CC", cap, a="out", b="inp")
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(4))
    netlist.add("RB", unit, a="out", b="vss", body="vss")
    return netlist.build("capacitor_resistor", [inp("inp"), out("out"), ground("vss")])


@generator(parameters=units_pb2.Length, ports=[inp("inp"), out("out"), ground("vss")])
def excluded_child(p: units_pb2.Length, pdk: pdks.Pdk, netlist: Netlist) -> None:
    """The guarded case's input and capacitor, `p` square, placed as X1."""
    netlist.add("X1", guarded_input(p, pdk), inp="inp", out="out", vss="vss")


if __name__ == "__main__":
    PDK, MAGIC, NETGEN = sys.argv[1:4]
    del sys.argv[1:4]
    unittest.main()
