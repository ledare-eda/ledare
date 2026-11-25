"""Tests of the circuit's checks through the sign-off program's extension
(proposals/layout_in_rust.md, step 15a), of what the Python before the
crates raised and their tests don't reach: a module placed within itself, a
name's digits past Python's limit, a look-alike message, and a mapping's
own keys."""

from __future__ import annotations

import sys
import unittest
from typing import Any, cast

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell, GuardRingStatement
from ledare.layout.geometry import Rect
from ledare.pdk import model_bins_pb2, signoff_pb2
from ledare.signoff.device_sizes import device_sizes
from ledare.signoff.mos_capacitors import mos_capacitors
from ledare.signoff.speed_critical_fanout import speed_critical_fanout
from ledare.signoff.well_bias import well_bias


def _selfish() -> circuit_pb2.Package:
    """A package whose top module places itself."""
    package = circuit_pb2.Package(top="top")
    top = package.modules.add(name="top")
    top.netlist.instances.add(name="X1", module="top")
    return package


class CycleTest(unittest.TestCase):
    def test_a_module_placed_within_itself_raises_a_recursion_error(self) -> None:
        package = _selfish()
        sizes = signoff_pb2.DeviceSizes()
        sizes.limits.SetInParent()
        bias = signoff_pb2.WellBias()
        bias.limits.n_well = "LU.9"
        for check in (
            lambda: speed_critical_fanout.nets(package),
            lambda: mos_capacitors.capacitors(package),
            lambda: device_sizes.findings(package, sizes, model_bins_pb2.ModelBins()),
            lambda: well_bias.findings(package, bias, {}),
            lambda: well_bias.held(package, {}),
        ):
            with self.assertRaises(RecursionError):
                check()

    def test_a_cell_placed_within_itself_raises_a_recursion_error(self) -> None:
        child = Cell("child")
        child.freeze()
        cell = Cell("top")
        placed = cell.place("X1", child)
        cell.freeze()
        # Placed within itself, as no drawing places a cell, through the
        # instance's own setter.
        placed.cell = cell
        with self.assertRaises(RecursionError):
            list(well_bias.second_rings(cell, {}))


class DigitsTest(unittest.TestCase):
    def test_a_name_past_pythons_digits_raises_its_value_error(self) -> None:
        for digit in ("1", "\u0661"):
            with self.subTest(digit=digit):
                run = digit * (sys.get_int_max_str_digits() + 1)
                self._past(f"M{run}", run)

    def test_a_part_of_digits_that_arent_decimal_raises_its_value_error(self) -> None:
        """Superscript two after a number, a part of its own, which
        Python's `str.isdigit` reads as a digit and its `int` refuses; and a
        name where it is no part of its own, which it read as text."""
        self._past("M1\u00b2", "\u00b2")
        package = circuit_pb2.Package(top="top")
        top = package.modules.add(name="top")
        top.netlist.devices.add(name="M\u00b2").mosfet.g = "clk"
        top.netlist.intents.add().speed_critical.net = "clk"
        (net,) = speed_critical_fanout.nets(package)
        self.assertEqual(net.devices, ("M\u00b2",))

    def _past(self, name: str, part: str) -> None:
        """The ValueError of a net's device `name`, of Python's `int` of its
        `part`."""
        package = circuit_pb2.Package(top="top")
        top = package.modules.add(name="top")
        top.netlist.devices.add(name=name).mosfet.g = "clk"
        top.netlist.intents.add().speed_critical.net = "clk"
        with self.assertRaises(ValueError) as found:
            speed_critical_fanout.nets(package)
        with self.assertRaises(ValueError) as python:
            int(part)
        self.assertEqual(str(found.exception), str(python.exception))


class LookAlikeTest(unittest.TestCase):
    def test_a_look_alike_of_a_package_is_refused(self) -> None:
        class Proxy:
            __class__ = circuit_pb2.Package
            modules = ()

            def SerializeToString(self) -> bytes:  # noqa: N802
                return _selfish().SerializeToString()

        proxy = Proxy()
        self.assertIsInstance(proxy, circuit_pb2.Package)
        with self.assertRaises(TypeError):
            speed_critical_fanout.nets(proxy)  # ty: ignore[invalid-argument-type]


class KeysTest(unittest.TestCase):
    def test_the_second_rings_join_by_the_mappings_keys(self) -> None:
        """A mapping keyed "Top", whose module is named otherwise: the
        cell's ring on its port joins the module's net, as the Python's
        `modules.get` read it."""
        inner = Cell("inner")
        side = Rect(0, 0, 1, 1)
        inner.guard_rings.append(
            GuardRingStatement(
                "second", "p", False, (), side, side, side, side, around="first"
            )
        )
        inner.freeze()
        top = Cell("Top")
        top.place("X1", inner)
        top.freeze()
        module = circuit_pb2.Module(name="elsewhere")
        module.netlist.instances.add(name="X1", module="inner").connections.add(
            port="p", net="vss"
        )
        (ring,) = well_bias.second_rings(top, {"Top": module})
        self.assertEqual((ring.net, ring.path), ("vss", ()))

        class Unlisted(dict[str, circuit_pb2.Module]):
            """A mapping that can't list its entries, which the lookup
            never asks it to."""

            def items(self) -> Any:
                raise AssertionError("the lookup listed the mapping")

        (ring,) = well_bias.second_rings(top, Unlisted(Top=module))
        self.assertEqual((ring.net, ring.path), ("vss", ()))
        # An entry that no cell names, malformed, which the lookup never
        # reads.
        malformed = cast(
            dict[str, circuit_pb2.Module], {"Top": module, "unused": object()}
        )
        (ring,) = well_bias.second_rings(top, malformed)
        self.assertEqual((ring.net, ring.path), ("vss", ()))


if __name__ == "__main__":
    unittest.main()
