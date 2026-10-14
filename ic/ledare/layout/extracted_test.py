from __future__ import annotations

import unittest

from ic.ledare import units
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import extracted
from ic.ledare.layout.extracted import ExtractedError
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import Block, Netlist, ground, inp, out, supply
from ic.ledare.sim import netlister
from ic.ledare.sim.netlister import NetlistError


def _schematic(pdk: pdk_lib.Pdk) -> Block:
    netlist = Netlist()
    resistor = pdk.resistor_class("poly_high").resistor(l=units.um(10))
    netlist.add("R1", resistor, a="a", b="y", body="vss")
    netlist.net("vdd")
    return netlist.build("cell", [inp("a"), out("y"), supply("vdd"), ground("vss")])


class ExtractedTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("sky130A")
        self.schematic = _schematic(self.pdk)
        self.spice = f"""\
* extracted
.subckt {self.schematic.name} a y
+ vss vdd
R0 a y 1k
C0 y vss 1f
.ends
"""

    def test_ports_follow_the_extracted_pins(self) -> None:
        block = extracted.block(self.schematic, self.spice)
        self.assertEqual(block.pins, ("a", "y", "vss", "vdd"))
        roles = {port.name: port.role for port in block.module.ports}
        self.assertEqual(
            roles, {port.name: port.role for port in self.schematic.module.ports}
        )
        self.assertEqual(block.name, f"{self.schematic.name}_extracted")
        self.assertFalse(block.ideal)

    def test_benches_instantiate_the_extracted_subcircuit(self) -> None:
        bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        bench.add(
            "DUT",
            extracted.block(self.schematic, self.spice),
            a="in",
            y="out",
            vdd="vdd",
            vss="gnd",
        )
        bench.add("V1", parts.vsource(1.0), p="vdd", n="gnd")
        bench.add("V2", parts.vsource(0.5), p="in", n="gnd")
        text = netlister.circuit(bench.build("bench", [ground("gnd")]).package, None)
        name = f"{self.schematic.name}_extracted"
        self.assertIn(f"XDUT in out 0 vdd {name}\n", text)
        self.assertIn(f".subckt {name} a y\n+ vss vdd\n", text)

    def test_schematic_and_extracted_in_one_netlist(self) -> None:
        bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        for name, dut in (
            ("S", self.schematic),
            ("L", extracted.block(self.schematic, self.spice)),
        ):
            bench.add(name, dut, a=f"a{name}", y=f"y{name}", vdd="vdd", vss="gnd")
        package = bench.build("bench", [ground("gnd")]).package
        text = netlister.circuit(package, self.pdk.descriptor)
        self.assertEqual(text.count(f".subckt {self.schematic.name} "), 1)
        self.assertEqual(text.count(f".subckt {self.schematic.name}_extracted "), 1)
        # Without the renaming, the netlist would define the subcircuit twice.
        for module in package.modules:
            if module.WhichOneof("body") == "external_spice":
                module.external_spice.subckt = self.schematic.name
        with self.assertRaisesRegex(NetlistError, "are both subcircuit"):
            netlister.circuit(package, self.pdk.descriptor)

    def test_ends_is_renamed(self) -> None:
        spice = self.spice.replace(".ends\n", f".ends {self.schematic.name}\n")
        block = extracted.block(self.schematic, spice)
        self.assertIn(f".ends {block.name}\n", block.module.external_spice.spice)

    def test_pins_must_be_the_schematic_ports(self) -> None:
        spice = self.spice.replace("+ vss vdd", "+ vss vdd VSUBS")
        with self.assertRaisesRegex(ExtractedError, "has pins a y vss vdd VSUBS"):
            extracted.block(self.schematic, spice)

    def test_subcircuit_must_be_the_schematic_module(self) -> None:
        spice = self.spice.replace(self.schematic.name, "other")
        with self.assertRaisesRegex(ExtractedError, "is other, not"):
            extracted.block(self.schematic, spice)

    def test_one_subcircuit(self) -> None:
        with self.assertRaisesRegex(ExtractedError, "found 2"):
            extracted.block(self.schematic, self.spice + self.spice)


if __name__ == "__main__":
    unittest.main()
