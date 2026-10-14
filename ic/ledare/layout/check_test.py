"""Tests that DRC and LVS find what they should, on each PDK.

Usage: check_test.py <pdk> <magic rlocation> <netgen rlocation>
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

import gdstk
from gdsfactory.components import rectangle
from python.runfiles import runfiles

from ic.ledare import units
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import eda, extracted
from ic.ledare.layout.layout import Component, Layout, straight_route
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout, inp
from ic.ledare.sim import netlister
from ic.ledare.spec.conditions import nominal

PDK = ""
MAGIC = ""
NETGEN = ""


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


def _nfet(pdk: pdk_lib.Pdk, width_um: float) -> Block:
    netlist = Netlist()
    core = pdk.device_class("core")
    nmos = core.nmos(w=units.um(width_um), l=2 * core.min_length_nm, fingers=2)
    netlist.add("M1", nmos, d="d", g="g", s="s", b="s")
    return netlist.build("nfet", [inout("d"), inp("g"), ground("s")])


def _nfet_layout(block: Block, pdk: pdk_lib.Pdk) -> Component:
    layout = Layout(block, pdk)
    mosfet = layout.top << layout.mosfet("M1")
    layout.top << straight_route(
        layout.glayout, mosfet.ports["source_W"], mosfet.ports["tie_W_top_met_E"]
    )
    for port, net in (("gate_W", "g"), ("drain_E", "d"), ("tie_S_top_met_S", "s")):
        layout.pin(mosfet.ports[port], net)
    return layout.finish()


class CheckTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load(PDK)
        self.magic = _runfile(MAGIC)
        self.netgen = _runfile(NETGEN)
        self.directory = Path(tempfile.mkdtemp())
        self.block = _nfet(self.pdk, 1)
        self.gds = self.directory / "nfet.gds"
        _nfet_layout(self.block, self.pdk).write_gds(self.gds)

    def _lvs(self, reference: str) -> eda.Lvs:
        cell, extracted = eda.extract(
            self.magic, self.pdk, self.gds, self.directory / "ext"
        )
        self.assertEqual(cell, self.block.name)
        spice = self.directory / "reference.spice"
        spice.write_text(reference)
        return eda.lvs(
            self.netgen,
            self.pdk,
            (extracted, cell),
            (spice, cell),
            self.directory / "lvs",
        )

    def _reference(self, block: Block) -> str:
        text = netlister.subcircuits(block.package, self.pdk.descriptor)
        return text.replace(block.name, self.block.name)

    def test_drc_passes_a_clean_layout(self) -> None:
        result = eda.drc(
            self.magic, self.pdk, self.gds, self.directory / "drc", "drc(full)"
        )
        self.assertEqual(
            (result.cell, result.violations, result.rules), (self.block.name, 0, {})
        )

    def test_drc_finds_a_narrow_wire(self) -> None:
        layout = Layout(self.block, self.pdk)
        dirty = Component("dirty")
        dirty << rectangle(size=(0.1, 2), layer=layout.glayout.get_glayer("met2"))
        gds = self.directory / "dirty.gds"
        dirty.write_gds(gds)
        result = eda.drc(self.magic, self.pdk, gds, self.directory / "drc", "drc(full)")
        self.assertGreater(result.violations, 0)
        self.assertEqual(sum(result.rules.values()), result.violations)
        self.assertTrue(any("width" in rule for rule in result.rules), result.rules)

    def test_drc_needs_one_top_cell(self) -> None:
        library = gdstk.Library()
        for name in ("a", "b"):
            library.new_cell(name).add(gdstk.rectangle((0, 0), (1, 1), layer=1))
        gds = self.directory / "two.gds"
        library.write_gds(str(gds))
        with self.assertRaisesRegex(eda.ToolError, "one top cell"):
            eda.drc(self.magic, self.pdk, gds, self.directory / "drc", "drc(full)")

    def test_drc_style_must_exist(self) -> None:
        with self.assertRaisesRegex(eda.ToolError, "no DRC style"):
            eda.drc(self.magic, self.pdk, self.gds, self.directory / "drc", "drc(nope)")

    def test_extracted_device_simulates_like_the_schematic(self) -> None:
        """Catches sizes in the extracted netlist that the simulator reads
        differently, e.g. in other units; capacitances don't change DC.

        Both are in one testbench, as a post-layout block is next to other
        devices, so that settings in the extracted netlist that would change
        how other devices are read (such as `.option scale`) show too.
        """
        spice = eda.extract_parasitics(
            self.magic, self.pdk, self.gds, self.directory / "pex"
        )
        dut = extracted.block(self.block, spice.read_text())
        (condition,) = nominal.resolve(self.pdk)
        bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        bench.add("VG", parts.vsource(condition.vdd / 2), p="g", n="gnd")
        for name, device in (("SCHEMATIC", self.block), ("LAYOUT", dut)):
            bench.add(
                f"V{name}", parts.vsource(condition.vdd / 2), p=f"d_{name}", n="gnd"
            )
            bench.add(name, device, d=f"d_{name}", g="g", s="gnd")
        result = condition.simulator.op(bench.build("bench", [ground("gnd")]))
        schematic = abs(result.scalar_i("VSCHEMATIC"))
        layout = abs(result.scalar_i("VLAYOUT"))
        self.assertGreater(schematic, 1e-6)
        self.assertAlmostEqual(layout / schematic, 1, delta=0.02)

    def test_lvs_matches_the_schematic(self) -> None:
        result = self._lvs(self._reference(self.block))
        self.assertTrue(result.netlists_match, result.result)
        self.assertTrue(result.properties_match)

    def test_lvs_finds_a_different_size(self) -> None:
        result = self._lvs(self._reference(_nfet(self.pdk, 2)))
        self.assertTrue(result.netlists_match, result.result)
        self.assertFalse(result.properties_match)

    def test_lvs_finds_a_different_connection(self) -> None:
        name = netlister.spice_name(
            self.block.module.netlist.devices[0], self.pdk.descriptor
        )
        reference = self._reference(self.block).replace(
            f"{name} d g s s", f"{name} g d s s"
        )
        self.assertNotEqual(reference, self._reference(self.block))
        result = self._lvs(reference)
        self.assertFalse(result.netlists_match, result.result)

    def test_lvs_finds_a_different_pin(self) -> None:
        reference = self._reference(self.block).replace(" d g s\n", " d g x\n")
        reference = reference.replace(" s s ", " x x ")
        result = self._lvs(reference)
        self.assertFalse(result.netlists_match, result.result)


if __name__ == "__main__":
    PDK, MAGIC, NETGEN = sys.argv[1:4]
    del sys.argv[1:4]
    unittest.main()
