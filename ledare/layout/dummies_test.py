# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests dummies.py: the dummies that a layout's cells report, by module,
and the circuit that LVS compares a layout with."""

from __future__ import annotations

import unittest
from collections import OrderedDict
from collections.abc import Callable
from types import MappingProxyType
from typing import Any, cast

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout import dummies, reference_netlist
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Block, Netlist, ground, inout, inp
from ledare.toolbox.ngspice.compile.subcircuits import subcircuits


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


class Unprintable:
    """A value whose repr raises, as a refusal must not call it."""

    def __repr__(self) -> str:
        raise RuntimeError("no repr")


class DummiesTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")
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
        """Each module's cell's dummies, once however often it is placed;
        modules without leave none."""
        cell = self._cells()
        found = dummies.by_module(cell)
        self.assertEqual(list(found), [self.leaf])
        self.assertEqual([d.name for d in found[self.leaf]], ["dummy1"])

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
        spice = reference_netlist.netlist(
            self.block.package, dummies.by_module(self._cells()), self.pdk.descriptor
        )
        dummy = next(line for line in spice.splitlines() if "dummy1" in line)
        self.assertRegex(dummy, r"^Xdummy1 d s d s ")
        # Without dummies, the schematic's netlist.
        self.assertEqual(
            reference_netlist.netlist(self.block.package, {}, self.pdk.descriptor),
            subcircuits(self.block.package, self.pdk.descriptor),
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

    def test_drawn_takes_exactly_the_types_that_it_states(self) -> None:
        """A Package, a dict of str to list of Device, and None or a dict
        of str to frozenset of str, each refused otherwise with a TypeError
        that names its type, never read another way, nor printed, as its
        `__repr__` could raise in the TypeError's place; names are valid
        Unicode text."""
        package = self.block.package
        dummy = _dummy("d1", self.block, self.leaf)
        given = {self.leaf: [dummy]}
        turned = {self.leaf: frozenset({"M1"})}
        many = "dummies must be a dict of str to list of Device, not"
        some = "turned must be None or a dict of str to frozenset of str, not"
        refused: list[tuple[type[Exception], str, Callable[[], object]]] = [
            (
                TypeError,
                "package must be a Package, not Module",
                lambda: dummies.drawn(cast(Any, package.modules[0]), given, turned),
            ),
            (
                TypeError,
                "package must be a Package, not Unprintable",
                lambda: dummies.drawn(cast(Any, Unprintable()), given),
            ),
            (
                TypeError,
                f"{many} OrderedDict",
                lambda: dummies.drawn(package, cast(Any, OrderedDict(given))),
            ),
            (
                TypeError,
                f"{many} mappingproxy",
                lambda: dummies.drawn(package, cast(Any, MappingProxyType(given))),
            ),
            (
                TypeError,
                f"{many} one with a key of type int",
                lambda: dummies.drawn(package, cast(Any, {1: [dummy]})),
            ),
            (
                TypeError,
                f"{many} one with a key of type Unprintable",
                lambda: dummies.drawn(package, cast(Any, {Unprintable(): [dummy]})),
            ),
            (
                TypeError,
                f"{many} one that maps {self.leaf!r} to a value of type tuple",
                lambda: dummies.drawn(package, cast(Any, {self.leaf: (dummy,)})),
            ),
            (
                TypeError,
                f"{many} one that maps {self.leaf!r} to a list holding a value of "
                "type Mosfet",
                lambda: dummies.drawn(package, cast(Any, {self.leaf: [dummy.mosfet]})),
            ),
            (
                TypeError,
                f"{many} one that maps {self.leaf!r} to a list holding a value of "
                "type Unprintable",
                lambda: dummies.drawn(package, cast(Any, {self.leaf: [Unprintable()]})),
            ),
            (
                TypeError,
                f"{some} list",
                lambda: dummies.drawn(package, given, cast(Any, [])),
            ),
            (
                TypeError,
                f"{some} one that maps {self.leaf!r} to a value of type set",
                lambda: dummies.drawn(package, given, cast(Any, {self.leaf: {"M1"}})),
            ),
            (
                TypeError,
                f"{some} one that maps {self.leaf!r} to a frozenset holding a value "
                "of type int",
                lambda: dummies.drawn(
                    package, given, cast(Any, {self.leaf: frozenset({1})})
                ),
            ),
            (
                UnicodeEncodeError,
                "surrogates not allowed",
                lambda: dummies.drawn(package, {"x\ud800": [dummy]}),
            ),
            (
                UnicodeEncodeError,
                "surrogates not allowed",
                lambda: dummies.drawn(package, {}, {self.leaf: frozenset({"x\ud800"})}),
            ),
        ]
        for error, words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(error) as raised:
                    call()
                self.assertIn(words, str(raised.exception))
        # A message whose bytes don't decode and encode back to themselves:
        # a non-canonical varint, and a field of another wire type.
        for data in ("a0068100", "0801"):
            with self.subTest(data=data):
                with self.assertRaisesRegex(
                    ValueError,
                    "package's bytes don't decode and encode back to themselves",
                ):
                    dummies.drawn(
                        circuit_pb2.Package.FromString(bytes.fromhex(data)), {}
                    )
                odd = circuit_pb2.Device.FromString(bytes.fromhex(data))
                with self.assertRaisesRegex(
                    ValueError,
                    rf"dummies\['{self.leaf}'\]'s Device's bytes don't decode and "
                    "encode back",
                ):
                    dummies.drawn(package, {self.leaf: [odd]})
        # What it takes: the drawn circuit, a Package of its own.
        drawn = dummies.drawn(package, given, turned)
        self.assertIs(type(drawn), circuit_pb2.Package)
        self.assertIsNot(drawn, package)
        self.assertEqual(dummies.drawn(package, {}, None), package)


if __name__ == "__main__":
    unittest.main()
