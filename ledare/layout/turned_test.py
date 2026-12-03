# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of turned.py: the devices that a cell turns a quarter, by module,
read through the message. The top plates that stand turned a quarter in
the top cell's frame, the LVS reference's swap of a turned MIM capacitor's
width and length, and the flat extraction's swap back are the crate
`turned`'s, and its tests' (devices/turned_tests.rs)."""

from __future__ import annotations

import unittest
from typing import Any, cast

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, turned
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Block, Netlist, inout

# The pair's capacitors' top plates in its own frame: C1's, which the pair
# turns, 8 um along x, and C2's, upright, 5 um along x.
_C1 = (0, 0, 8000, 5000)
_C2 = (10000, 0, 15000, 8000)


def _pair(pdk: pdk_lib.Pdk) -> Block:
    """Two MIM capacitors 5 um wide and 8 um long, C1 from a to b and C2
    from a to c, and a resistor, R1, from b to c."""
    netlist = Netlist()
    mim = pdk.capacitor_class("mim").capacitor(w=units.um(5), l=units.um(8))
    netlist.add("C1", mim, a="a", b="b")
    netlist.add("C2", mim, a="a", b="c")
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(4))
    netlist.add("R1", unit, a="b", b="c", body="a")
    return netlist.build("pair", [inout("a"), inout("b"), inout("c")])


def _two(pdk: pdk_lib.Pdk) -> Block:
    """Two `_pair`s, X1 and X2, on nets of their own but a."""
    netlist = Netlist()
    pair = _pair(pdk)
    netlist.add("X1", pair, a="p", b="q1", c="r1")
    netlist.add("X2", pair, a="p", b="q2", c="r2")
    ports = ("p", "q1", "r1", "q2", "r2")
    return netlist.build("two", [inout(n) for n in ports])


def _module(package: circuit_pb2.Package, prefix: str) -> str:
    (name,) = [m.name for m in package.modules if m.name.startswith(prefix)]
    return name


def _plate() -> str:
    return pdk_testing.load("gf180mcuD").descriptor.layout.capacitors[0].plate


def _library(
    package: circuit_pb2.Package,
    x1: tuple[int, bool],
    x2: tuple[int, bool],
) -> cell_pb2.Library:
    """The cells of `_two`: the pair's, with C1's and C2's top plates, which
    turns C1 and R1 a quarter in its own frame, placed as X1 at the origin
    and X2 at x = 100 um, turned and mirrored as given."""
    pair, two = _module(package, "pair"), _module(package, "two")
    library = cell_pb2.Library(top=two, pdk="gf180mcuD")
    child = library.cells.add(name=pair)
    for x0, y0, x1_, y1 in (_C1, _C2):
        child.geometry.shapes.add(
            layer=_plate(), rect=cell_pb2.Rect(x0=x0, y0=y0, x1=x1_, y1=y1), net="a"
        )
    child.geometry.turned.add(
        device="C1",
        rotation=90,
        plates=[cell_pb2.Rect(x0=_C1[0], y0=_C1[1], x1=_C1[2], y1=_C1[3])],
    )
    child.geometry.turned.add(device="R1", rotation=270, mirror=True)
    top = library.cells.add(name=two)
    for name, x, (rotation, mirror) in (("X1", 0, x1), ("X2", 100_000, x2)):
        top.geometry.placements.add(
            name=name, cell=pair, x=x, rotation=rotation, mirror=mirror
        )
    return library


class ByModuleTest(unittest.TestCase):
    def test_the_cells_that_turn_devices(self) -> None:
        package = _two(pdk_testing.load("gf180mcuD")).package
        library = _library(package, (0, False), (0, False))
        self.assertEqual(
            turned.by_module(library), {_module(package, "pair"): {"C1", "R1"}}
        )


class BoundaryTest(unittest.TestCase):
    """`by_module` takes exactly the type that it states, refusing any
    other with a TypeError that names its type, never read another way."""

    def setUp(self) -> None:
        self.package = _two(pdk_testing.load("gf180mcuD")).package
        self.library = _library(self.package, (90, False), (0, False))

    def test_each_refusal(self) -> None:
        with self.assertRaises(TypeError) as raised:
            turned.by_module(cast(Any, self.library.cells[0]))
        self.assertIn("library must be a Library, not Cell", str(raised.exception))

    def test_by_module_reads_the_fields_as_the_python_did(self) -> None:
        """`by_module` reads each cell's name and turned records through the
        message, for a drawing's speed, as the Python read them: a library
        that holds an unknown field or a field of another wire type, at its
        root or in a cell, gives what the library without it gives."""
        found = turned.by_module(self.library)
        for data in ("a0068100", "0801"):
            with self.subTest(data=data):
                odd = cell_pb2.Library()
                odd.CopyFrom(self.library)
                odd.MergeFromString(bytes.fromhex(data))
                odd.cells[0].MergeFromString(bytes.fromhex(data))
                self.assertNotEqual(
                    odd.SerializeToString(), self.library.SerializeToString()
                )
                self.assertEqual(turned.by_module(odd), found)

    def test_what_they_take(self) -> None:
        """The type that it states, an answer of its own: a dict of
        frozensets."""
        found = turned.by_module(self.library)
        self.assertIs(type(found), dict)
        self.assertEqual({type(v) for v in found.values()}, {frozenset})


if __name__ == "__main__":
    unittest.main()
