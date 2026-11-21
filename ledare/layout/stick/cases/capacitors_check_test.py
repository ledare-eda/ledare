"""The capacitors' cases on Stick (fixture_goldens.py, capacitors.py),
capacitor rows among native rows, on a PDK: each that its picture's draws
on read and drawn from its diagram, passing DRC and LVS, every symmetry
statement's point with its image, and `over` and `among` drawn the same
with every name's order reversed (ledare/layout/routing/renaming.py); and,
on a PDK that asks for a substrate tie between a large fill exclusion and
a channel near it, the guarded case's schematic on rows with their tap row
below the input, not between it and its large capacitor, refused by
`Layout.finish`, as the PDK's DRC finds them (intervening_rows.py), and
`finish` agreeing with the DRC of each of four ties beside it: cases of
rows that the test places, which have no routing and so no diagram. As
the pictures' capacitors_check_test.py holds their pictures.

Usage: capacitors_check_test.py <pdk> <magic rlocation> <netgen rlocation>
    --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from collections.abc import Callable
from pathlib import Path

from python.runfiles import runfiles

from ledare import units
from ledare.layout import dummies, gds
from ledare.layout.layout import (
    Layout,
    LayoutError,
    capacitors,
    frame,
    resistors,
    ring,
    row,
    tap,
)
from ledare.layout.routing.renaming import fingerprints
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.cases.capacitors import GUARDED_SIDE, guarded_input
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdks
from ledare.schematic.schematic import Block, Netlist, ground, inp, out
from ledare.signoff.drc import drc_check
from ledare.signoff.lvs import lvs_check
from tools.python import sharded_unittest

PDK = MAGIC = NETGEN = ""


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


# The guarded case's rows with their tap row below the input, not between
# it and the capacitor, as the pictures' capacitor_cases.py places them: the
# rule's refusal's fixture.
UNGUARDED_ROWS = (
    capacitors("CC", name="cc", contacts="left"),
    row("MN", name="nmos", sd="down"),
    tap("vss", name="ground"),
)


def cases() -> list[fixture_goldens.Fixture]:
    """The family's cases that draw on the test's PDK, and `guarded` where
    it does, as the pictures' test draws their GUARDED beside their CASES."""
    found = [*fixture_goldens.fixtures("capacitors"), fixture_goldens.GUARDED]
    return [f for f in found if PDK in f.pdks]


class CapacitorsCheckTest(unittest.TestCase):
    def check_drawn(self, name: str) -> None:
        """The case `name` drawn on the test's PDK passes DRC and LVS, or,
        where its picture's draws on no such PDK, is skipped."""
        found = {f.name: f for f in cases()}
        if name not in found:
            self.skipTest(f"{name} draws on gf180mcuD alone")
        case = found[name]
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        pdk = case.pdk(PDK)
        block = case.block(PDK)
        cell = case.drawn(PDK).cell
        directory = root / case.name
        directory.mkdir(parents=True, exist_ok=True)
        drawing = directory / "layout.gds"
        gds.write(cell, Tech(pdk), drawing)
        drc = drc_check.drc_report(pdk, drawing, directory / "drc")
        self.assertEqual(drc.violations, 0, drc)
        spice = directory / "schematic.spice"
        spice.write_text(
            dummies.netlist(block.package, dummies.by_module(cell), pdk.descriptor)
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

    # A test a case, so that the shards deal them apart: guarded's is a DRC
    # run of an 86 um cell.
    def test_over_passes_drc_and_lvs(self) -> None:
        self.check_drawn("over")

    def test_among_passes_drc_and_lvs(self) -> None:
        self.check_drawn("among")

    def test_guarded_passes_drc_and_lvs(self) -> None:
        self.check_drawn("guarded")

    def test_every_point_has_its_image(self) -> None:
        for case in cases():
            with self.subTest(case=case.name):
                self.assertEqual(case.unpaired(PDK), "")

    def test_a_channel_without_its_tie_is_refused_as_drc_finds_it(self) -> None:
        """With the tap row below the input, its channels stand within
        20 um of the 85 um capacitor's fill exclusion with no tie between
        them: `finish` names each, and the PDK's DRC, on the rows as placed,
        finds them (DCF.11b); with it between them, the guarded case passes
        DRC and LVS above."""
        pdk = pdks.load(PDK)
        rules = pdk.descriptor.layout.intervening_rows
        layout = Layout(guarded_input(CaseParameters(), pdk), pdk)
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

    def check_tie(self, name: str) -> None:
        """Beside the 85 um capacitor, `finish` refuses what the PDK's DRC
        finds of DCF.11b and takes what it doesn't, on the rows of the tie
        `name` (`TIES`)."""
        pdk = pdks.load(PDK)
        if not pdk.descriptor.layout.intervening_rows.markers:
            self.skipTest(
                f"{PDK} asks for no tie between a fill exclusion and a channel"
            )
        tied, place = TIES[name]
        layout = Layout(_with_resistor(pdk), pdk)
        place(layout)
        named, found = self._verdicts(name, layout)
        self.assertEqual((not named, found == 0), (tied, tied), (named, found))
        if name == "taps_beside":
            self.assertTrue(all("a guard ring" in n for n in named), named)

    # A test a tie, so that the shards deal them apart: each is a DRC run
    # and a finish of an 86 um cell.
    def test_finish_agrees_with_the_drc_of_butted_taps(self) -> None:
        self.check_tie("butted")

    def test_finish_agrees_with_the_drc_of_a_resistors_tap(self) -> None:
        self.check_tie("resistor_tap")

    def test_finish_agrees_with_the_drc_of_a_rings_column(self) -> None:
        self.check_tie("ring_column")

    def test_finish_agrees_with_the_drc_of_taps_beside(self) -> None:
        self.check_tie("taps_beside")

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws each case's graph the same whatever its objects
        # are called (ledare/layout/routing/renaming.py), the capacitor
        # row's own space among them: `over` and `among`, as the pictures'
        # test holds theirs.
        for case in cases():
            if case.name == "guarded":
                continue
            with self.subTest(case=case.name):
                first, renamed = fingerprints(*case.renaming(PDK))
                self.assertEqual(renamed, first)


_CAP = capacitors("CC", name="cc", contacts="left")

# The ties beside the 85 um capacitor whose verdicts `finish` and the PDK's
# DRC agree on, each whether it ties the input's channels and how it places
# the rows: a guard ring's column between the capacitor and the input's
# frame beside it, and a resistor row's own tap between the capacitor and
# the input, are rows; the input's butted taps at its row's ends, and tap
# rows above and below it beside the capacitor, aren't.
TIES: dict[str, tuple[bool, Callable[[Layout], object]]] = {
    "butted": (
        False,
        lambda layout: layout.place_rows(
            _CAP,
            row("MN", name="input", sd="down", butted=True),
            tap("vss", name="ground"),
        ),
    ),
    "resistor_tap": (
        True,
        lambda layout: layout.place_rows(
            _CAP,
            resistors("RB", name="rb"),
            row("MN", name="input", sd="down"),
            tap("vss", name="ground"),
        ),
    ),
    "ring_column": (
        True,
        lambda layout: layout.place_frames(
            frame("left", _CAP),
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
            frame("left", _CAP),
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
    cap = pdk.capacitor_class("mim").capacitor(w=GUARDED_SIDE, l=GUARDED_SIDE)
    netlist.add("CC", cap, a="out", b="inp")
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(4))
    netlist.add("RB", unit, a="out", b="vss", body="vss")
    return netlist.build("capacitor_resistor", [inp("inp"), out("out"), ground("vss")])


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    PDK, MAGIC, NETGEN = rest[:3]
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest[3:]])
