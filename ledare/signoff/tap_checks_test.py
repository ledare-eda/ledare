"""Tests of the taps' checks through the sign-off program's extension
(proposals/layout_in_rust.md, step 15b), of what the Python before the
crates raised that their tests don't reach: a cell placed within itself, a
device's name whose digits are past Python's limit, and a look-alike."""

from __future__ import annotations

import sys
import unittest
from types import SimpleNamespace
from typing import Any, cast

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect, Transform
from ledare.layout.taps import taps
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff_pb2
from ledare.signoff.butted_taps import butted_taps
from ledare.signoff.tap_contacts import tap_contacts
from ledare.signoff.tap_distance import tap_distance


def _finger(device: str) -> Any:
    run = Rect(0, 0, 1000, 1000)
    return cast(
        Any,
        SimpleNamespace(
            path="", device=device, diffusion=run, channel=run, direction="y"
        ),
    )


class TapChecksTest(unittest.TestCase):
    def test_a_cell_placed_within_itself_raises_a_recursion_error(self) -> None:
        child = Cell("child")
        child.freeze()
        cell = Cell("top")
        placed = cell.place("X1", child)
        cell.freeze()
        placed.cell = cell
        package = circuit_pb2.Package(top="top")
        package.modules.add(name="top").netlist.devices.add(
            name="M1"
        ).mosfet.SetInParent()
        tech = Tech(pdk_lib.load("gf180mcuD"))
        empty = taps.Distances(taps.Drawing((), (), ()))
        with self.assertRaises(RecursionError):
            tap_distance.findings(
                cell, package, tech, fingers=[_finger("M1")], distances=empty
            )

    def test_the_classes_are_read_before_the_drawing(self) -> None:
        """A cell placed within itself, after a sibling whose shape its
        placement moves past 64 bits: the classes' RecursionError, as the
        Python read the classes before it drew the taps, not the drawing's
        OverflowError."""
        far = Cell("far")
        far.add("diff", Rect(2**62, 0, 2**62 + 1, 1), "")
        far.freeze()
        child = Cell("child")
        child.freeze()
        cell = Cell("top")
        cell.place("X0", far).transform = Transform(2**62, 0, 0, False)
        placed = cell.place("X1", child)
        cell.freeze()
        placed.cell = cell
        package = circuit_pb2.Package(top="top")
        package.modules.add(name="top").netlist.devices.add(
            name="M1"
        ).mosfet.SetInParent()
        tech = Tech(pdk_lib.load("gf180mcuD"))
        with self.assertRaises(OverflowError):
            list(cell.flat())
        with self.assertRaises(RecursionError):
            tap_distance.findings(cell, package, tech, fingers=[_finger("M1")])

    def test_a_diffusion_that_isnt_a_rect_is_refused(self) -> None:
        cell = Cell("top")
        cell.freeze()
        package = circuit_pb2.Package(top="top")
        package.modules.add(name="top").netlist.devices.add(
            name="M1"
        ).mosfet.SetInParent()
        tech = Tech(pdk_lib.load("gf180mcuD"))
        empty = taps.Distances(taps.Drawing((), (), ()))
        finger = cast(
            Any, SimpleNamespace(path="", device="M1", diffusion=(0, 0, 1, 1))
        )
        with self.assertRaises(TypeError):
            tap_distance.findings(
                cell, package, tech, fingers=[finger], distances=empty
            )

    def test_a_name_past_pythons_digits_raises_its_value_error(self) -> None:
        digits = "1" * (sys.get_int_max_str_digits() + 1)
        cell = Cell("top")
        cell.freeze()
        hazard = signoff_pb2.TapContacts()
        hazard.limits.at_least_fraction = 0.03
        well = taps.Distances(taps.Drawing((Rect(-5000, -5000, 5000, 5000),), (), ()))
        with self.assertRaises(ValueError) as found:
            tap_contacts.findings(
                cell,
                circuit_pb2.Package(top="top"),
                hazard,
                fingers=[_finger(f"M{digits}")],
                distances=well,
            )
        with self.assertRaises(ValueError) as python:
            int(digits)
        self.assertEqual(str(found.exception), str(python.exception))

    def test_a_look_alike_of_a_package_is_refused(self) -> None:
        class Proxy:
            __class__ = circuit_pb2.Package
            modules = ()

        cell = Cell("top")
        cell.freeze()
        with self.assertRaises(TypeError):
            butted_taps.ends(cell, cast(Any, Proxy()), [_finger("M1")])


if __name__ == "__main__":
    unittest.main()
