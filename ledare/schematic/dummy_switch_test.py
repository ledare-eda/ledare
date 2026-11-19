"""Tests a schematic's dummy switches (`DummySwitch`): the statement and
its own refusals, its expansion into the circuit, the clocks' complements
on their ports (`clock(..., complement=...)`), that a schematic whose
circuit validation refuses fails to build, `describe_intents`, and the
size of a dummy from its switch's (`dummy_switch_size`). What validation
refuses of a dummy switch and of a complement, from a circuit of any
source, is tested on circuits in ledare/circuit/circuit_test.py, with
`complements` and `ratio`."""

from __future__ import annotations

import dataclasses
import re
import unittest
from collections.abc import Mapping, Sequence
from fractions import Fraction
from typing import Any, cast

from ledare import parameters_pb2, units
from ledare.circuit import circuit_pb2
from ledare.circuit.validate import CircuitError
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.intents import DummySwitch, Intent, dummy_switch_size
from ledare.schematic.schematic import (
    Block,
    Netlist,
    PortSpec,
    clock,
    ground,
    inout,
)

HALF = Fraction(1, 2)


def _ports(clk: str = "clkb", clkb: str = "clk") -> list[PortSpec]:
    """The switch's ports: clk states `clk` as its complement, and clkb
    `clkb`, by default each the other. No pin is on g."""
    return [
        inout("a"),
        inout("y"),
        inout("g", no_connect=True),
        clock("clk", complement=clk),
        clock("clkb", complement=clkb),
        ground("vss"),
    ]


class DummySwitchTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.core = self.pdk.device_class("core")

    def build(
        self,
        *intents: Intent,
        dummy: Mapping[str, str] | None = None,
        width: int = 1000,
        fingers: int = 1,
        ports: Sequence[PortSpec] | None = None,
    ) -> Block:
        """M1, an NMOS switch of two fingers 1 um wide from a to y, clocked
        by clk; MD1, an NMOS of `fingers` fingers `width` nm wide in all,
        on the nets `dummy` (by default its drain and source on y, its gate
        on clkb, its bulk vss), both of the least length; and `intents`, by
        default MD1 stated as M1's dummy switch on y, half as wide."""
        least = units.nm(self.core.min_length_nm)
        netlist = Netlist()
        for net in ("a", "y", "g", "clk", "clkb", "vss"):
            netlist.net(net)
        m1 = self.core.nmos(w=units.um(2), l=least, fingers=2)
        netlist.add("M1", m1, d="y", g="clk", s="a", b="vss")
        md = self.core.nmos(w=units.nm(width), l=least, fingers=fingers)
        nets = {"d": "y", "g": "clkb", "s": "y", "b": "vss"}
        netlist.add("MD1", md, **(dummy or nets))
        if not intents:
            intents = (DummySwitch("MD1", switch="M1", node="y", ratio=HALF),)
        netlist.add_intents(*intents)
        return netlist.build("switch", ports or _ports())

    def test_a_dummy_switch_is_module_content_and_inspectable(self) -> None:
        block = self.build()
        (intent,) = block.module.netlist.intents
        self.assertEqual(
            intent.dummy_switch,
            circuit_pb2.DummySwitch(
                dummy="MD1", switch="M1", node="y", numerator=1, denominator=2
            ),
        )
        self.assertIn(
            "structural: MD1/M1: dummy switch on y, 1/2 as wide (from DummySwitch)",
            block.describe_intents(),
        )
        # The ratio in lowest terms, and a statement made twice once.
        twice = self.build(
            DummySwitch("MD1", switch="M1", node="y", ratio=Fraction(2, 4)),
            DummySwitch("MD1", switch="M1", node="y", ratio=HALF),
        )
        self.assertEqual(twice.package, block.package)
        # The statement is the module's content, which names it.
        netlist = Netlist()
        netlist.net("g")
        m1 = self.core.nmos(w=units.um(2), l=self.core.min_length_nm, fingers=2)
        netlist.add("M1", m1, d="y", g="clk", s="a", b="vss")
        md = self.core.nmos(w=units.um(1), l=self.core.min_length_nm)
        netlist.add("MD1", md, d="y", g="clkb", s="y", b="vss")
        self.assertNotEqual(netlist.build("switch", _ports()).name, block.name)

    def test_a_clock_states_its_complement_on_its_port(self) -> None:
        # Both ports state it, each naming the other.
        ports = {p.name: p for p in self.build().module.ports}
        self.assertEqual(ports["clk"].complement, "clkb")
        self.assertEqual(ports["clkb"].complement, "clk")

    def test_a_complement_stated_on_one_port_fails_to_build(self) -> None:
        # clkb's alone, as `clock("clk"), clock("clkb", complement="clk")`
        # stated it, or clk's alone.
        for clk, clkb, problem in (
            (
                "",
                "clk",
                "port clkb states clk as its complement, but clk states none: "
                'state it on both ports, each naming the other (clock("clk", '
                'complement="clkb"))',
            ),
            (
                "clkb",
                "",
                "port clk states clkb as its complement, but clkb states none: "
                'state it on both ports, each naming the other (clock("clkb", '
                'complement="clk"))',
            ),
        ):
            with (
                self.subTest(clk=clk, clkb=clkb),
                self.assertRaisesRegex(CircuitError, re.escape(problem)),
            ):
                self.build(ports=_ports(clk=clk, clkb=clkb))

    def test_a_complement_that_names_another_port_fails_to_build(self) -> None:
        # g, a third clock port, names clk, which names clkb.
        ports = [
            clock("g", complement="clk", no_connect=True) if p.name == "g" else p
            for p in _ports()
        ]
        with self.assertRaisesRegex(
            CircuitError,
            re.escape(
                "port g states clk as its complement, but clk states clkb as its "
                "own; a clock has one complement, stated on both ports, each "
                "naming the other"
            ),
        ):
            self.build(ports=ports)

    def test_a_dummy_switch_wider_than_its_switch(self) -> None:
        # Twice as wide, as a dummy that takes other devices' charge too.
        block = self.build(
            DummySwitch("MD1", switch="M1", node="y", ratio=Fraction(2)),
            width=4000,
            fingers=4,
        )
        self.assertIn(
            "structural: MD1/M1: dummy switch on y, 2 as wide (from DummySwitch)",
            block.describe_intents(),
        )

    def test_a_refused_circuit_fails_to_build(self) -> None:
        """A schematic whose circuit validation refuses fails to build, with
        validation's message: of a dummy switch, and of a complement."""
        # The dummy's gate on clk leaves no pin on clkb.
        clkb_open = [
            dataclasses.replace(p, no_connect=True) if p.name == "clkb" else p
            for p in _ports()
        ]
        cases = [
            (
                lambda: self.build(
                    dummy={"d": "y", "g": "clk", "s": "y", "b": "vss"},
                    ports=clkb_open,
                ),
                "dummy switch MD1 of M1 on y: the dummy's gate is on clk, not on "
                "clkb, the complement of the switch's clock, clk",
            ),
            (
                lambda: self.build(ports=_ports(clkb="nope")),
                "port clkb states nope as its complement, which is no port of the "
                "module",
            ),
        ]
        for build, message in cases:
            with (
                self.subTest(message),
                self.assertRaisesRegex(CircuitError, re.escape(message)),
            ):
                build()

    def test_a_ratio_is_a_positive_fraction(self) -> None:
        for ratio in (Fraction(0), Fraction(-1, 2), 0.5, True):
            with self.subTest(ratio=ratio), self.assertRaises(ValueError):
                DummySwitch("MD1", switch="M1", node="y", ratio=cast(Any, ratio))


class SizeTest(unittest.TestCase):
    def size(
        self, w: int, fingers: int = 1, multiplier: int = 1
    ) -> parameters_pb2.MosfetSize:
        return parameters_pb2.MosfetSize(
            w=units.nm(w), l=units.nm(280), fingers=fingers, multiplier=multiplier
        )

    def test_fewer_fingers_of_the_switchs_width_where_they_divide(self) -> None:
        # M11 of the double tail on gf180mcuD, 8 um in four fingers.
        self.assertEqual(
            dummy_switch_size(self.size(8000, 4), HALF), self.size(4000, 2)
        )
        # On sky130A, 28 um in eight fingers, three eighths as wide.
        self.assertEqual(
            dummy_switch_size(self.size(28000, 8), Fraction(3, 8)),
            self.size(10500, 3),
        )
        # Twice as wide: twice the fingers.
        self.assertEqual(
            dummy_switch_size(self.size(700, 1), Fraction(2)), self.size(1400, 2)
        )
        # The multiplier and the length are the switch's.
        self.assertEqual(
            dummy_switch_size(self.size(2000, 2, multiplier=3), HALF),
            self.size(1000, 1, multiplier=3),
        )

    def test_narrower_fingers_where_they_dont(self) -> None:
        # M3 of the double tail, one finger 1 um wide.
        self.assertEqual(dummy_switch_size(self.size(1000, 1), HALF), self.size(500, 1))
        self.assertEqual(
            dummy_switch_size(self.size(3000, 3), HALF), self.size(1500, 3)
        )

    def test_fingers_of_whole_nanometres(self) -> None:
        with self.assertRaisesRegex(ValueError, "no whole number of nanometres"):
            dummy_switch_size(self.size(1001, 1), HALF)
        with self.assertRaisesRegex(ValueError, "fingers are positive, not 0"):
            dummy_switch_size(self.size(1000, 0), HALF)
        for ratio in (Fraction(0), Fraction(-1), 0.5):
            with self.subTest(ratio=ratio), self.assertRaises(ValueError):
                dummy_switch_size(self.size(1000), cast(Any, ratio))


if __name__ == "__main__":
    unittest.main()
