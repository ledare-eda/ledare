# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

from __future__ import annotations

import unittest

from ledare import units
from ledare.circuit import circuit_pb2, external_spice
from ledare.circuit.external_spice import Spice
from ledare.layout import names
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Block, Netlist, ground, inout, inp


def _parsed(pdk: pdk_lib.Pdk, name: str, pins: str, cards: list[str]) -> Spice:
    """Subcircuit `name` with `pins` of `cards`, an extracted netlist, as
    the grammar parses it with the cells of `pdk`'s classes."""
    text = "\n".join([f".subckt {name} {pins}", *cards, ".ends"]) + "\n"
    return external_spice.parse(name, text, external_spice.vocabulary(pdk.descriptor))


def _stack(pdk: pdk_lib.Pdk) -> Block:
    """Two transistors in series, with internal net m."""
    netlist = Netlist()
    nmos = pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
    netlist.add("M1", nmos, d="d", g="g", s="m", b="s")
    netlist.add("M2", nmos, d="m", g="g", s="s", b="s")
    return netlist.build("stack", [inout("d"), inp("g"), ground("s")])


def _stacks(pdk: pdk_lib.Pdk) -> Block:
    """Two stacks in series, with internal net mid."""
    netlist = Netlist()
    stack = _stack(pdk)
    netlist.add("X1", stack, d="d", g="g", s="mid")
    netlist.add("X2", stack, d="mid", g="g", s="s")
    return netlist.build("stacks", [inout("d"), inp("g"), ground("s")])


class NamesTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")
        self.block = _stacks(self.pdk)
        self.cell = self.block.package.modules[0].netlist.devices[0].mosfet.cell

    def test_nets_inside_blocks_are_named_with_their_instances(self) -> None:
        devices = {d.name: d.nets for d in names.schematic_devices(self.block.package)}
        self.assertEqual(
            devices,
            {
                "XX1.M1": ("d", "g", "XX1.m", "mid"),
                "XX1.M2": ("XX1.m", "g", "mid", "mid"),
                "XX2.M1": ("mid", "g", "XX2.m", "s"),
                "XX2.M2": ("XX2.m", "g", "s", "s"),
            },
        )

    def test_a_name_in_the_flat_netlist_by_its_path(self) -> None:
        """A device or net of the top's own keeps its name; one inside
        placed cells has each instance's subcircuit before it, the
        outermost first."""
        self.assertEqual(names.flat_name("", "M1"), "M1")
        self.assertEqual(names.flat_name("X1", "mid"), "XX1.mid")
        self.assertEqual(names.flat_name("X1/X3", "M1"), "XX1.XX3.M1")

    def _dummies(self) -> dict[str, list[circuit_pb2.Device]]:
        """A dummy that the stack's cell reports, at the end of its row:
        its source and drain on d, the end region's net, and its gate on
        its bulk, s; in the flat netlist, each stack's own."""
        stack = self.block.package.modules[0]
        mosfet = circuit_pb2.Mosfet()
        mosfet.CopyFrom(stack.netlist.devices[0].mosfet)
        mosfet.d, mosfet.g, mosfet.s, mosfet.b = "d", "s", "d", "s"
        return {stack.name: [circuit_pb2.Device(name="dummy1", mosfet=mosfet)]}

    def test_dummies_that_the_cells_report(self) -> None:
        """Each placed stack's dummy, on the nets that the stack's ports are
        connected to there: X1's on d and mid, X2's on mid and s. That the
        extracted netlist with both names its nets as the schematic does is
        the crate `net_names`' (circuit/net_names_tests.rs's
        `the_dummies_that_the_cells_report`)."""
        dummies = names.dummy_devices(self.block.package, self._dummies())
        self.assertEqual(
            {d.name: d.nets for d in dummies},
            {
                "XX1.dummy1": ("d", "mid", "d", "mid"),
                "XX2.dummy1": ("mid", "s", "mid", "s"),
            },
        )

    def test_nodes_are_on_their_nets(self) -> None:
        nets = {"XX1.m", "M1.d", "XX1.n2"}
        self.assertEqual(names.net("XX1.m.t2", nets), "XX1.m")
        self.assertEqual(names.net("M1.d.n13", nets), "M1.d")
        self.assertEqual(names.net("M1.d", nets), "M1.d")
        # A net named like a network's node.
        self.assertEqual(names.net("XX1.n2", nets), "XX1.n2")
        self.assertEqual(names.net("XX1.n2.t0", nets), "XX1.n2")
        # Non-ASCII digits don't count as a resistor-network suffix.
        self.assertEqual(names.net("a.b\u0663", nets), "a.b\u0663")

    def test_a_diode_is_anode_then_cathode(self) -> None:
        """A diode's terminals are compared in order, anode then cathode: one
        extracted the other way round is another circuit, which matches no
        schematic device, where a resistor's or a capacitor's ends may be
        either way round. The names check's refusal of it is the crate
        `net_names`' (circuit/net_names_tests.rs's
        `a_diode_is_anode_then_cathode`)."""
        netlist = Netlist()
        diode = self.pdk.diode_class("ndiode").diode(w=units.um(1), l=units.um(1))
        netlist.add("D", diode, a="vss", c="g")
        block = netlist.build("diode", [inout("g"), ground("vss")])
        cell = block.module.netlist.devices[0].pdk_diode.cell
        self.assertEqual(names.diode_cells(block.package), frozenset({cell}))
        good = _parsed(self.pdk, "diode", "g vss", [f"D0 vss.t0 g.t0 {cell} area=1p"])
        self.assertEqual(
            [
                (d.name, [s.name for s in group])
                for d, group in names.matched(good, block.package)
            ],
            [("D0", ["D"])],
        )
        swapped = _parsed(
            self.pdk, "diode", "g vss", [f"D0 g.t0 vss.t0 {cell} area=1p"]
        )
        self.assertEqual(names.matched(swapped, block.package), [])

    def test_devices_in_parallel_are_one(self) -> None:
        netlist = Netlist()
        nmos = self.pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
        for name in ("Ma", "Mb"):
            netlist.add(name, nmos, d="d", g="g", s="s", b="s")
        block = netlist.build("split", [inout("d"), inp("g"), ground("s")])
        cell = block.module.netlist.devices[0].mosfet.cell
        spice = _parsed(
            self.pdk,
            "split",
            "d g s",
            [f"X0 d.t0 g.t0 s.t0 s.t1 {cell}", f"X1 s.t2 g.t1 d.t1 s.t3 {cell}"],
        )
        groups = {
            tuple(d.name for d in group)
            for _, group in names.matched(spice, block.package)
        }
        self.assertEqual(groups, {("Ma", "Mb")})


if __name__ == "__main__":
    unittest.main()
