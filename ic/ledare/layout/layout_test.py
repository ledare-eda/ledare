from __future__ import annotations

import unittest

from ic.ledare import units
from ic.ledare.layout.layout import Layout, LayoutError, layout
from ic.ledare.parameters_pb2 import NoParameters
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block, Generator, Netlist, ground, inout, inp


def _nfet_block(pdk: pdk_lib.Pdk) -> Block:
    netlist = Netlist()
    core = pdk.device_class("core")
    netlist.add(
        "M1",
        core.nmos(w=units.um(1), l=units.um(0.5), fingers=2),
        d="d",
        g="g",
        s="s",
        b="s",
    )
    netlist.add(
        "R1",
        pdk.resistor_class("poly_high").resistor(l=units.um(10)),
        a="d",
        b="g",
        body="s",
    )
    return netlist.build("nfet", [inout("d"), inp("g"), ground("s")])


def _nfet(params: NoParameters, pdk: pdk_lib.Pdk) -> Block:
    return _nfet_block(pdk)


nfet = Generator("nfet", NoParameters, _nfet)


class LayoutTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.layout = Layout(_nfet_block(self.pdk), self.pdk)

    def test_mosfet_has_the_schematic_size(self) -> None:
        mosfet = self.layout.mosfet("M1")
        # Two fingers: three source/drain contacts and two gates.
        gates = [
            name
            for name in mosfet.ports
            if name.endswith("_gate_E") and "row0_col" in name
        ]
        self.assertEqual(len(gates), 2)

    def test_mosfet_size_comes_from_the_schematic(self) -> None:
        with self.assertRaisesRegex(LayoutError, "width come from the schematic"):
            self.layout.mosfet("M1", width=2.0)

    def test_mosfet_must_be_a_mosfet_in_the_schematic(self) -> None:
        with self.assertRaisesRegex(LayoutError, "no device 'M2'"):
            self.layout.mosfet("M2")
        with self.assertRaisesRegex(LayoutError, "R1 is not a MOSFET"):
            self.layout.mosfet("R1")

    def test_pin_must_be_a_port(self) -> None:
        mosfet = self.layout.top << self.layout.mosfet("M1")
        with self.assertRaisesRegex(LayoutError, "no port 'x'"):
            self.layout.pin(mosfet.ports["gate_W"], "x")

    def test_pin_must_be_on_metal(self) -> None:
        mosfet = self.layout.top << self.layout.mosfet("M1")
        poly = next(p for name, p in mosfet.ports.items() if "col0_gate_W" in name)
        with self.assertRaisesRegex(LayoutError, "not a metal"):
            self.layout.pin(poly, "g")

    def test_every_port_needs_a_pin(self) -> None:
        mosfet = self.layout.top << self.layout.mosfet("M1")
        self.layout.pin(mosfet.ports["gate_W"], "g")
        with self.assertRaisesRegex(LayoutError, "port d, s has no pin"):
            self.layout.finish()

    def test_finished_layout_is_named_after_the_module(self) -> None:
        @layout(schematic=nfet)
        def nfet_layout(params: NoParameters, layout: Layout) -> None:
            mosfet = layout.top << layout.mosfet("M1")
            for port, net in (("gate_W", "g"), ("drain_E", "d"), ("source_E", "s")):
                layout.pin(mosfet.ports[port], net)

        component = nfet_layout(NoParameters(), self.pdk)
        self.assertEqual(component.name, nfet(NoParameters(), self.pdk).name)
        self.assertEqual(
            sorted(label.text for label in component.labels), ["d", "g", "s"]
        )


if __name__ == "__main__":
    unittest.main()
