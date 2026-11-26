"""Tests the butted taps' check of cells (butted_taps.py) drawn with the
rows on both PDKs: the devices at a row's outer ends whose sources are on
their bodies, NMOS and PMOS, butted (`row(..., butted=True)`) and not,
turned up and down; a mirrored row's devices of one finger, whose sources
the rows share at the axis unless they butt them; a source that isn't on
its body; a placed block's devices, which are its own; and the check's
run by the PDK's answer."""

from __future__ import annotations

import unittest

from ledare.layout.cell import Cell
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import signoff_pb2
from ledare.schematic.intents import ParasiticSymmetry, Symmetric
from ledare.schematic.schematic import (
    Block,
    Netlist,
    ground,
    inout,
    inp,
    out,
    supply,
)
from ledare.signoff import diagrams, measuring
from ledare.signoff.butted_taps import butted_taps

PDKS = ("gf180mcuD", "sky130A")
GF180 = pdk_lib.load("gf180mcuD")
LU8 = signoff_lib.load(GF180).butted_taps


def _block(pdk: pdk_lib.Pdk) -> Block:
    """MOSFETs of two fingers 1 um wide: MS, an NMOS from y to vss, its
    sources on its body, at both ends of its diffusion; MD, an NMOS from s
    to z, neither on it; MP, a PMOS from w to vdd, its sources on its body;
    and MA and MB, NMOS of one finger, mirror images, from a and b to vss."""
    core = pdk.device_class("core")
    netlist = Netlist()
    two = core.nmos(w=2000, l=core.min_length_nm, fingers=2)
    one = core.nmos(w=1000, l=core.min_length_nm)
    netlist.add("MS", two, d="y", g="g", s="vss", b="vss")
    netlist.add("MD", two, d="z", g="h", s="s", b="vss")
    netlist.add(
        "MP",
        core.pmos(w=2000, l=core.min_length_nm, fingers=2),
        d="w",
        g="k",
        s="vdd",
        b="vdd",
    )
    netlist.add("MA", one, d="a", g="ga", s="vss", b="vss")
    netlist.add("MB", one, d="b", g="gb", s="vss", b="vss")
    netlist.add_intents(Symmetric(("MA", "MB")), ParasiticSymmetry())
    ports = [
        inout(n) for n in ("y", "g", "z", "h", "s", "w", "k", "a", "ga", "b", "gb")
    ]
    return netlist.build("butted_check", [*ports, supply("vdd"), ground("vss")])


def _drawn(pdk: pdk_lib.Pdk, butted: bool, up: bool = True) -> tuple[Block, Cell]:
    """MP's row, MS's, MD's and MA and MB's mirrored row, all but MD's
    butted or not, each between tap rows of its bulk, turned `up` or the
    other way, unrouted, as the sign-off checks read a cell: placed from a
    diagram of rows alone."""
    block = _block(pdk)
    sd, other = ("up", "down") if up else ("down", "up")
    butt = f", butted = {butted}"
    layout, _ = diagrams.rows(
        block,
        "butted.stk",
        pdk,
        diagrams.frame_of(
            'power := rail("vdd")',
            f'mp := row("MP", sd = "{sd}"{butt})',
            'well := rail("vdd")',
            'top := rail("vss")',
            f'ms := row("MS", sd = "{other}"{butt})',
            'middle := rail("vss")',
            f'md := row("MD", sd = "{sd}")',
            'lower := rail("vss")',
            f'pair := row("MA | MB", sd = "{other}"{butt})',
            'bottom := rail("vss")',
        ),
    )
    layout.cell.freeze()
    return block, layout.cell


# The ends that the check holds, by device and side: every device whose
# source is on its body, MA and MB at the mirrored row's outer ends, whose
# sources the rows unbutted share at the axis, and not MD.
_HELD = [
    ("MA", "left"),
    ("MB", "right"),
    ("MP", "left"),
    ("MP", "right"),
    ("MS", "left"),
    ("MS", "right"),
]


class FindingsTest(unittest.TestCase):
    def test_an_unbutted_source_on_its_body_falls_short(self) -> None:
        """Each device at a row's outer end whose source is on its body, NMOS
        and PMOS, turned up and down, a finding citing LU.8; MA's and MB's
        too, whose drains stand at the mirrored row's outer ends, as the
        rows turn them to share their sources at the axis, which butting
        them would turn outwards; MD, its source off its body, none."""
        for name in PDKS:
            for up in (True, False):
                with self.subTest(name, up=up):
                    block, cell = _drawn(pdk_lib.load(name), butted=False, up=up)
                    ends = butted_taps.ends(cell, block.package)
                    self.assertEqual(sorted((e.device, e.side) for e in ends), _HELD)
                    self.assertFalse(any(e.butted for e in ends))
                    found = butted_taps.findings(cell, block.package, LU8)
                    self.assertEqual([f.item for f in found], ["MA", "MB", "MP", "MS"])
                    (ms,) = [f for f in found if f.item == "MS"]
                    self.assertEqual(
                        (ms.hazard, ms.source), ("butted_taps", LU8.source)
                    )
                    self.assertTrue(ms.guideline)
                    self.assertIn("left and right ends", ms.context)
                    self.assertIn("LU.8", ms.context)
                    self.assertEqual(butted_taps.held(cell, block.package), 4)

    def test_butted_rows_sources_are_held(self) -> None:
        """The same rows butted, turned up and down: each end butted, the
        mirrored row's sources turned to its outer ends; no finding."""
        for name in PDKS:
            for up in (True, False):
                with self.subTest(name, up=up):
                    block, cell = _drawn(pdk_lib.load(name), butted=True, up=up)
                    ends = butted_taps.ends(cell, block.package)
                    self.assertEqual(sorted((e.device, e.side) for e in ends), _HELD)
                    self.assertTrue(all(e.butted for e in ends))
                    self.assertEqual(butted_taps.findings(cell, block.package, LU8), [])

    def test_a_placed_block_s_devices_are_its_own(self) -> None:
        """A parent that places the rows' block holds none of its devices,
        which the block's own sign-off holds."""
        child, cell = _drawn(GF180, butted=False)
        netlist = Netlist()
        ports = ("y", "g", "z", "h", "s", "w", "k", "a", "ga", "b", "gb")
        netlist.add("X1", child, **{p: p for p in ports}, vdd="vdd", vss="vss")
        parent = netlist.build(
            "parent",
            [
                *(inp(p) if p.startswith("g") else out(p) for p in ports),
                supply("vdd"),
                ground("vss"),
            ],
        )
        top = Cell(parent.name)
        top.place("X1", cell)
        top.freeze()
        self.assertEqual(butted_taps.ends(top, parent.package), [])
        self.assertEqual(butted_taps.findings(top, parent.package, LU8), [])

    def test_it_runs_by_the_pdk_s_answer(self) -> None:
        """gf180mcuD answers it by LU.8, which the sign-off checks' action
        runs; sky130A unchecked, which it lists without a finding."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _drawn(pdk, butted=False)
                found = measuring.measure(cell.library(pdk.name), block.package, pdk)
                hazards = [f.hazard for f in found.findings]
                answer = signoff_lib.load(pdk).butted_taps
                if answer.HasField("limits"):
                    self.assertIn("butted_taps", found.checked)
                    self.assertEqual(hazards.count("butted_taps"), 4)
                else:
                    self.assertNotIn("butted_taps", hazards)
                    self.assertIn("butted_taps", [u.hazard for u in found.unchecked])
        unchecked = signoff_pb2.ButtedTaps()
        unchecked.unchecked.reason = "a test's"
        block, cell = _drawn(GF180, butted=False)
        self.assertEqual(butted_taps.findings(cell, block.package, unchecked), [])


if __name__ == "__main__":
    unittest.main()
