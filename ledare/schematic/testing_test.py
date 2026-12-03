# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests for the helpers of tests that build schematics."""

from __future__ import annotations

import unittest

from ledare.circuit import circuit_pb2
from ledare.circuit.validate import CircuitError
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Netlist, ground, inout, inp
from ledare.schematic.testing import fragment


def _floating() -> Netlist:
    """Two NMOS whose gates share net g, which nothing but gates is on."""
    core = pdk_testing.load("sky130A").device_class("core")
    netlist = Netlist()
    for name, d in (("M1", "y1"), ("M2", "y2")):
        netlist.add(name, core.nmos(w=420, l=150), d=d, g="g", s="vss", b="vss")
    return netlist


class FragmentTest(unittest.TestCase):
    def test_a_fragment_makes_every_net_a_port(self) -> None:
        """Each net a bidirectional signal port, by default, so that a gate
        that the parts alone leave floating passes validation."""
        with self.assertRaisesRegex(CircuitError, "float"):
            _floating().build("parts", [inout("y1"), inout("y2"), ground("vss")])
        block = fragment(_floating(), "parts")
        ports = block.module.ports
        self.assertEqual([p.name for p in ports], ["g", "vss", "y1", "y2"])
        self.assertEqual({p.direction for p in ports}, {circuit_pb2.Port.INOUT})
        self.assertEqual({p.role for p in ports}, {circuit_pb2.Port.SIGNAL})
        self.assertTrue(block.name.startswith("parts_"))

    def test_a_fragment_takes_the_kind_of_its_ports(self) -> None:
        """Every port of the kind that `port` makes."""
        block = fragment(_floating(), "parts", inp)
        directions = {p.direction for p in block.module.ports}
        self.assertEqual(directions, {circuit_pb2.Port.INPUT})


if __name__ == "__main__":
    unittest.main()
