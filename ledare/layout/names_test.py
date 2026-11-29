# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

from __future__ import annotations

import unittest

from ledare import units
from ledare.circuit import circuit_pb2, external_spice
from ledare.circuit.external_spice import Spice
from ledare.layout import names
from ledare.layout.names import NamesError
from ledare.pdk import pdk as pdk_lib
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
        self.pdk = pdk_lib.load("gf180mcuD")
        self.block = _stacks(self.pdk)
        self.cell = self.block.package.modules[0].netlist.devices[0].mosfet.cell

    def _spice(self, *devices: str) -> Spice:
        lines = [
            f"X{k} {nodes} {self.cell} w=1u l=0.5u" for k, nodes in enumerate(devices)
        ]
        return _parsed(self.pdk, self.block.name, "d g s", lines)

    def _good(self) -> list[str]:
        """The extracted devices, as Magic names their terminals' nodes:
        drain, gate, source and bulk, each on a node of its net's network."""
        return [
            "d.t0 g.t0 XX1.m.t0 mid.t2",
            "XX1.m.t1 g.t1 mid.t0 mid.t3",
            "mid.t1 g.t2 XX2.m.t0 s.t0",
            "XX2.m.t1 g.t3 s.t1 s.t2",
        ]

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

    def test_names_of_the_schematic_pass(self) -> None:
        names.check(self._spice(*self._good()), self.block.package)

    def test_source_and_drain_may_be_either_way_round(self) -> None:
        devices = self._good()
        devices[0] = "XX1.m.t0 g.t0 d.t0 mid.t2"
        names.check(self._spice(*devices), self.block.package)

    def test_a_label_on_the_wrong_net(self) -> None:
        devices = self._good()
        # X2's internal net, labelled as X1's.
        devices[2] = "mid.t1 g.t2 XX1.m.t2 s.t0"
        with self.assertRaisesRegex(NamesError, "X2 .* is no schematic device"):
            names.check(self._spice(*devices), self.block.package)

    def test_a_net_without_a_label(self) -> None:
        devices = self._good()
        devices[1] = "a_5_8.t0 g.t1 mid.t0 mid.t3"
        with self.assertRaisesRegex(NamesError, "a_5_8, which the schematic has no"):
            names.check(self._spice(*devices), self.block.package)

    def test_every_schematic_device_is_extracted(self) -> None:
        with self.assertRaisesRegex(NamesError, "XX2.M2 .* is not in the extracted"):
            names.check(self._spice(*self._good()[:3]), self.block.package)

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
        connected to there: X1's on d and mid, X2's on mid and s; the
        extracted netlist with both names its nets as the schematic
        does."""
        dummies = names.dummy_devices(self.block.package, self._dummies())
        self.assertEqual(
            {d.name: d.nets for d in dummies},
            {
                "XX1.dummy1": ("d", "mid", "d", "mid"),
                "XX2.dummy1": ("mid", "s", "mid", "s"),
            },
        )
        extracted = [
            *self._good(),
            "d.t1 mid.t4 d.t2 mid.t5",
            "mid.t6 s.t3 mid.t7 s.t4",
        ]
        names.check(
            self._spice(*extracted), self.block.package, dummies=self._dummies()
        )

    def test_a_device_that_is_no_schematic_device_or_dummy(self) -> None:
        """A dummy whose gate is on the wrong net, and a reported dummy
        that isn't extracted; without the reported dummies, the extracted
        ones are no schematic devices."""
        extracted = [*self._good(), "d.t1 g.t4 d.t2 mid.t5", "mid.t6 s.t3 mid.t7 s.t4"]
        with self.assertRaises(NamesError) as raised:
            names.check(
                self._spice(*extracted), self.block.package, dummies=self._dummies()
            )
        problems = str(raised.exception).splitlines()[1:]
        self.assertEqual(len(problems), 2, problems)
        self.assertRegex(
            problems[0], r"^X4 \(.* on d g d mid\) is no schematic device or dummy"
        )
        self.assertRegex(
            problems[1], r"^XX1.dummy1 \(.* on d mid d mid\) is not in the extracted"
        )
        good = [*self._good(), "d.t1 mid.t4 d.t2 mid.t5", "mid.t6 s.t3 mid.t7 s.t4"]
        with self.assertRaisesRegex(NamesError, r"X4 .* is no schematic device: a"):
            names.check(self._spice(*good), self.block.package)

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

    def test_cells_extracted_under_other_names(self) -> None:
        """GF180MCU's MIM capacitor is cap_mim_2f0fF in the schematic and
        cap_mim_2f0_m4m5_noshield in extracted netlists."""
        netlist = Netlist()
        mim = self.pdk.capacitor_class("mim").capacitor(w=units.um(5), l=units.um(5))
        netlist.add("C", mim, a="top", b="bottom")
        block = netlist.build("cap", [inout("top"), inout("bottom")])
        cell = block.module.netlist.devices[0].pdk_capacitor.cell
        extracted = self.pdk.capacitor_class("mim").descriptor.extracted_cell
        spice = _parsed(self.pdk, "cap", "top bottom", [f"X0 top bottom {extracted}"])
        with self.assertRaisesRegex(names.NamesError, "is no schematic device"):
            names.check(spice, block.package)
        names.check(spice, block.package, {extracted: cell})

    def test_a_diode_is_anode_then_cathode(self) -> None:
        """A diode's terminals are compared in order, anode then cathode: one
        extracted the other way round is another circuit, which the names
        check refuses, where a resistor's or a capacitor's ends may be
        either way round."""
        netlist = Netlist()
        diode = self.pdk.diode_class("ndiode").diode(w=units.um(1), l=units.um(1))
        netlist.add("D", diode, a="vss", c="g")
        block = netlist.build("diode", [inout("g"), ground("vss")])
        cell = block.module.netlist.devices[0].pdk_diode.cell
        self.assertEqual(names.diode_cells(block.package), frozenset({cell}))
        good = _parsed(self.pdk, "diode", "g vss", [f"D0 vss.t0 g.t0 {cell} area=1p"])
        names.check(good, block.package)
        swapped = _parsed(
            self.pdk, "diode", "g vss", [f"D0 g.t0 vss.t0 {cell} area=1p"]
        )
        with self.assertRaises(NamesError) as raised:
            names.check(swapped, block.package)
        problems = str(raised.exception).splitlines()[1:]
        self.assertRegex(
            problems[0], rf"^D0 \({cell} on g vss\) is no schematic device"
        )
        self.assertRegex(
            problems[1], rf"^D \({cell} on vss g\) is not in the extracted"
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
        names.check(spice, block.package)
        groups = {
            tuple(d.name for d in group)
            for _, group in names.matched(spice, block.package)
        }
        self.assertEqual(groups, {("Ma", "Mb")})


if __name__ == "__main__":
    unittest.main()
