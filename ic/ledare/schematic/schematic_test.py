"""Tests for schematic generators, netlists and testbenches."""

from __future__ import annotations

import dataclasses
import unittest

from ic.ledare import parameters_pb2, units, units_pb2
from ic.ledare.circuit import circuit_pb2, devices
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic import parts
from ic.ledare.schematic.parts import Part
from ic.ledare.schematic.schematic import (
    Netlist,
    PortSpec,
    SchematicError,
    draw,
    generator,
    ground,
    inp,
    out,
    schematic,
    supply,
    testbench,
)

_INVERTER = """
               [vdd]
                |
                s
          *---gMPb---[vdd]
          |     d
   [a]----*     *----[y]
          |     d
          *---gMNb---[vss]
                s
                |
               [vss]
"""

_PORTS = [inp("a"), out("y"), supply("vdd"), ground("vss")]


@schematic(params=units_pb2.Length, ports=_PORTS, drawing=_INVERTER)
def inverter(p: units_pb2.Length, pdk: Pdk) -> dict[str, Part]:
    # A Length stands in for a block's parameter message here.
    core = pdk.device_class("core")
    length = units.length_nm(p)
    return {
        "MP": core.pmos(w=3 * core.min_width_nm, l=length),
        "MN": core.nmos(w=core.min_width_nm, l=length),
    }


def _device(block_module: circuit_pb2.Module, name: str) -> circuit_pb2.Device:
    return next(d for d in block_module.netlist.devices if d.name == name)


class SchematicTest(unittest.TestCase):
    def test_inverter_on_both_pdks(self) -> None:
        for name, nmos_cell, length in (
            ("sky130A", "sky130_fd_pr__nfet_01v8", 150),
            ("gf180mcuD", "nfet_03v3", 280),
        ):
            with self.subTest(pdk=name):
                block = inverter(units.nm(length), pdk_lib.load(name))
                module = block.module
                self.assertEqual(block.pins, ("a", "y", "vdd", "vss"))
                self.assertTrue(block.name.startswith("inverter_"))
                mn = _device(module, "MN")
                self.assertEqual(mn.mosfet.cell, nmos_cell)
                self.assertEqual(
                    devices.terminals(mn),
                    [("d", "y"), ("g", "a"), ("s", "vss"), ("b", "vss")],
                )
                self.assertEqual(sorted(module.netlist.nets), ["a", "vdd", "vss", "y"])

    def test_different_parameters_give_different_modules(self) -> None:
        sky130 = pdk_lib.load("sky130A")
        short = inverter(units.nm(150), sky130)
        long = inverter(units.nm(300), sky130)
        self.assertNotEqual(short.name, long.name)
        self.assertIs(inverter(units.nm(150), sky130), short)

    def test_hierarchy(self) -> None:
        sky130 = pdk_lib.load("sky130A")
        stage = inverter(units.nm(150), sky130)

        @generator(
            params=units_pb2.Length,
            ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
        )
        def buffer(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
            netlist.add("X1", stage, a="a", y="mid", vdd="vdd", vss="vss")
            netlist.add("X2", stage, a="mid", y="y", vdd="vdd", vss="vss")

        block = buffer(units.nm(0), sky130)
        self.assertEqual(
            sorted(m.name for m in block.package.modules),
            sorted([block.name, stage.name]),
        )
        instances = block.module.netlist.instances
        self.assertEqual([i.module for i in instances], [stage.name, stage.name])
        # The blocks placed are kept, with how they were made.
        self.assertIs(block.instance("X1"), stage)
        x2 = block.instance("X2").origin
        assert x2 is not None
        self.assertIs(x2.generator, inverter)
        self.assertEqual(x2.params, units.nm(150))
        with self.assertRaisesRegex(SchematicError, "no instance 'X3'"):
            block.instance("X3")

    def test_blocks_know_how_they_were_made(self) -> None:
        params = units.nm(150)
        block = inverter(params, pdk_lib.load("sky130A"))
        assert block.origin is not None
        self.assertIs(block.origin.generator, inverter)
        self.assertEqual(block.origin.params, params)
        # A copy, so that changing the parameters later changes nothing.
        self.assertIsNot(block.origin.params, params)
        # How a block was made is not part of its circuit.
        self.assertEqual(block, dataclasses.replace(block, origin=None))

    def test_required_parameters(self) -> None:
        # Parameters that a generator computes for another are checked as
        # parameter files are.
        @generator(params=parameters_pb2.MosfetSize, ports=[inp("g"), ground("s")])
        def mosfet(p: parameters_pb2.MosfetSize, pdk: Pdk, netlist: Netlist) -> None:
            netlist.net("g")
            netlist.net("s")

        size = parameters_pb2.MosfetSize(w=units.um(1))
        with self.assertRaisesRegex(SchematicError, "required parameters.*: l"):
            mosfet(size, pdk_lib.load("sky130A"))

    def test_ports_from_parameters(self) -> None:
        # An array's ports can follow from its parameters.
        def ports(p: units_pb2.Length) -> list[PortSpec]:
            return [inp(f"a{k}") for k in range(p.nm)] + [ground("vss")]

        @generator(params=units_pb2.Length, ports=ports)
        def bank(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
            resistor = pdk.resistor_class("poly_high").resistor(l=units.um(5))
            for k in range(p.nm):
                netlist.add(f"R{k}", resistor, a=f"a{k}", b="vss", body="vss")

        block = bank(units.nm(3), pdk_lib.load("sky130A"))
        self.assertEqual(
            [port.name for port in block.module.ports], ["a0", "a1", "a2", "vss"]
        )

    def test_drawn_hierarchy_with_nets_in_pin_lists(self) -> None:
        sky130 = pdk_lib.load("sky130A")
        stage = inverter(units.nm(150), sky130)

        @schematic(
            params=units_pb2.Length,
            ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
            drawing="""
    X1([a] y [vdd] [vss])     X2(a [y] [vdd] [vss])
           |                     |
           *-------[mid]---------*
""",
        )
        def buffer(p: units_pb2.Length, pdk: Pdk) -> dict[str, Part]:
            return {"X1": stage, "X2": stage}

        block = buffer(units.nm(0), sky130)
        self.assertEqual(block.pins, ("a", "y", "vdd", "vss"))
        self.assertEqual(
            sorted(block.module.netlist.nets), ["a", "mid", "vdd", "vss", "y"]
        )
        self.assertEqual(
            [
                (i.name, [(c.port, c.net) for c in i.connections])
                for i in block.module.netlist.instances
            ],
            [
                ("X1", [("a", "a"), ("vdd", "vdd"), ("vss", "vss"), ("y", "mid")]),
                ("X2", [("a", "mid"), ("vdd", "vdd"), ("vss", "vss"), ("y", "y")]),
            ],
        )

    def test_testbench(self) -> None:
        dut = inverter(units.nm(150), pdk_lib.load("sky130A"))
        bench = testbench(
            """
     *-pVDDn-*       *-pVINn-*
     |       |       |       |
   [vdd]   [gnd]   [in]    [gnd]

   DUT(a   y   vdd   vss)
       |   |    |     |
     [in] [out] [vdd] [gnd]
""",
            {"DUT": dut, "VDD": parts.vsource(1.8), "VIN": parts.vsource(0, ac=1)},
        )
        self.assertEqual(bench.module.kind, circuit_pb2.Module.TESTBENCH)
        self.assertEqual(bench.pins, ("gnd",))
        instance = bench.module.netlist.instances[0]
        self.assertEqual(
            [(c.port, c.net) for c in instance.connections],
            [("a", "in"), ("vdd", "vdd"), ("vss", "gnd"), ("y", "out")],
        )


class ErrorTest(unittest.TestCase):
    def test_part_missing_from_drawing(self) -> None:
        with self.assertRaisesRegex(SchematicError, "part R2 is not in the drawing"):
            draw("[a]-R1-[b]", {"R1": parts.resistor(1), "R2": parts.resistor(1)})

    def test_element_without_part(self) -> None:
        with self.assertRaisesRegex(
            SchematicError, "element R2 in the drawing has no part"
        ):
            draw("[a]-R1-R2-[b]", {"R1": parts.resistor(1)})

    def test_unconnected_pin(self) -> None:
        core = pdk_lib.load("sky130A").device_class("core")
        with self.assertRaisesRegex(
            SchematicError, "pin d, s, b of MN is not connected"
        ):
            draw("[a]---gMN", {"MN": core.nmos(w=420, l=150)})

    def test_dangling_pin(self) -> None:
        core = pdk_lib.load("sky130A").device_class("core")
        drawing = "\n".join(
            ["    [d]", "     |", "     d", "[g]-gMNb", "     s", "     |", "    [s]"]
        )
        with self.assertRaisesRegex(
            SchematicError, "pin b of MN is connected to nothing else"
        ):
            draw(drawing, {"MN": core.nmos(w=420, l=150)})

    def test_ideal_part_in_manufacturable_block(self) -> None:
        with self.assertRaisesRegex(SchematicError, "R1 is ideal"):
            draw("[a]-R1-[b]", {"R1": parts.resistor(1)})

    def test_port_not_in_drawing(self) -> None:
        netlist = draw(
            "[a]-R1-[b]", {"R1": parts.resistor(1)}, circuit_pb2.Module.TESTBENCH
        )
        with self.assertRaisesRegex(SchematicError, "port c of x is not connected"):
            netlist.build("x", [inp("a"), inp("c")])

    def test_unknown_pin(self) -> None:
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        with self.assertRaisesRegex(SchematicError, "has no pin q"):
            netlist.add("R1", parts.resistor(1), a="x", b="y", q="z")


if __name__ == "__main__":
    unittest.main()
