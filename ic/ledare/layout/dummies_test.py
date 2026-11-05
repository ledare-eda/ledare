"""Tests dummies.py: the dummies that a layout's cells report, by module,
and the circuit that LVS compares a layout with."""

from __future__ import annotations

import unittest

from ic.ledare import units
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import dummies, reported_dummies
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.geometry import Rect
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout, inp
from ic.ledare.sim import netlister


def _stack(pdk: pdk_lib.Pdk) -> Block:
    """Two transistors in series, placed twice in series by "stacks"."""
    nmos = pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
    stack = Netlist()
    stack.add("M1", nmos, d="d", g="g", s="m", b="s")
    stack.add("M2", nmos, d="m", g="g", s="s", b="s")
    leaf = stack.build("stack", [inout("d"), inp("g"), ground("s")])
    stacks = Netlist()
    stacks.add("X1", leaf, d="d", g="g", s="mid")
    stacks.add("X2", leaf, d="mid", g="g", s="s")
    return stacks.build("stacks", [inout("d"), inp("g"), ground("s")])


def _dummy(name: str, block: Block, module: str) -> circuit_pb2.Device:
    """A dummy of `module`'s first transistor's size, on d with its gate on
    s, its bulk."""
    found = next(m for m in block.package.modules if m.name == module)
    mosfet = circuit_pb2.Mosfet()
    mosfet.CopyFrom(found.netlist.devices[0].mosfet)
    mosfet.d, mosfet.g, mosfet.s, mosfet.b = "d", "s", "d", "s"
    mosfet.fingers, mosfet.multiplier = 2, 1
    return circuit_pb2.Device(name=name, mosfet=mosfet)


class DummiesTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.block = _stack(self.pdk)
        self.leaf = next(
            m.name for m in self.block.package.modules if m.name != self.block.name
        )

    def _cells(self) -> Cell:
        """The stacks' cell, placing the stack's cell, which reports a
        dummy, twice."""
        leaf = Cell(self.leaf)
        leaf.add("m1", Rect(0, 0, 10, 10), "d")
        leaf.dummy(_dummy("dummy1", self.block, self.leaf))
        leaf.freeze()
        top = Cell(self.block.name)
        top.place("X1", leaf)
        top.place("X2", leaf).move(1000, 0)
        top.freeze()
        return top

    def test_by_module(self) -> None:
        """Each module's cell's dummies, once however often it is placed,
        from the cells or from their library; modules without leave none."""
        cell = self._cells()
        found = dummies.by_module(cell)
        self.assertEqual(list(found), [self.leaf])
        self.assertEqual([d.name for d in found[self.leaf]], ["dummy1"])
        self.assertEqual(reported_dummies.of_library(cell.library("gf180mcuD")), found)

    def test_the_circuit_as_drawn(self) -> None:
        """Each module's netlist with its cell's dummies among its devices,
        in the netlist that LVS compares the layout with; the modules keep
        their names, which name the cells, and the package it is made from
        keeps its devices."""
        drawn = dummies.drawn(self.block.package, dummies.by_module(self._cells()))
        modules = {m.name: m for m in drawn.modules}
        self.assertEqual(set(modules), {m.name for m in self.block.package.modules})
        self.assertEqual(
            [d.name for d in modules[self.leaf].netlist.devices],
            ["M1", "M2", "dummy1"],
        )
        original = next(m for m in self.block.package.modules if m.name == self.leaf)
        self.assertEqual(len(original.netlist.devices), 2)
        spice = dummies.netlist(
            self.block.package, dummies.by_module(self._cells()), self.pdk.descriptor
        )
        dummy = next(line for line in spice.splitlines() if "dummy1" in line)
        self.assertRegex(dummy, r"^Xdummy1 d s d s ")
        # Without dummies, the schematic's netlist.
        self.assertEqual(
            dummies.netlist(self.block.package, {}, self.pdk.descriptor),
            netlister.subcircuits(self.block.package, self.pdk.descriptor),
        )

    def test_dummies_of_no_module_or_named_as_a_device(self) -> None:
        with self.assertRaisesRegex(
            ValueError, "dummies of other, which the circuit has no module of"
        ):
            dummies.drawn(
                self.block.package, {"other": [_dummy("d1", self.block, self.leaf)]}
            )
        with self.assertRaisesRegex(
            ValueError, f"{self.leaf} has a device or instance M2, the name of one"
        ):
            dummies.drawn(
                self.block.package, {self.leaf: [_dummy("M2", self.block, self.leaf)]}
            )


if __name__ == "__main__":
    unittest.main()
