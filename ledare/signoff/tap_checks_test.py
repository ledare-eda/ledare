"""Tests of the taps' checks through the sign-off program's extension
(proposals/layout_in_rust.md, step 15b), of what the Python before the
crates raised that their tests don't reach: a cell placed within itself, a
device's name whose digits are past Python's limit, and a look-alike; and
of the Rust path that the sign-off program reads them through
(`_report.Cells`), what
its binding takes exactly and how a missing rule crosses."""

from __future__ import annotations

import dataclasses
import gc
import sys
import unittest
from concurrent.futures import ThreadPoolExecutor
from types import SimpleNamespace
from typing import Any, cast

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect, Transform
from ledare.layout.rows.taps import taps
from ledare.layout.tech import Tech, TechError
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff_pb2
from ledare.signoff import _report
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


class CellsBindingTest(unittest.TestCase):
    """The Rust path's binding (`_report.Cells`, signoff/cells/cells.rs),
    of the path that the sign-off program reads the taps' checks through:
    what it takes exactly,
    refused before any of the caller's code runs."""

    def setUp(self) -> None:
        cell = Cell("top")
        cell.freeze()
        self.library = cell.library("gf180mcuD").SerializeToString()
        self.circuit = circuit_pb2.Package(top="top").SerializeToString()
        self.descriptor = pdk_lib.load("gf180mcuD").descriptor.SerializeToString()

    def test_its_arguments_are_exactly_bytes(self) -> None:
        ran: list[str] = []

        class Bytes(bytes):
            def __getattribute__(self, name: str) -> object:
                ran.append(name)
                return super().__getattribute__(name)

        class LookAlike:
            __class__ = bytes  # type: ignore[assignment]

            def __bytes__(self) -> bytes:
                ran.append("__bytes__")
                return b""

        for given in (Bytes(self.library), LookAlike(), bytearray(self.library), "top"):
            for at in range(3):
                args: list[Any] = [self.library, self.circuit, self.descriptor]
                args[at] = given
                with self.subTest(given=type(given).__name__, at=at):
                    with self.assertRaises(TypeError):
                        _report.Cells(args[0], args[1], args[2], TechError)
        with self.assertRaises(TypeError):
            _report.Cells(self.library, self.circuit, self.descriptor, "TechError")
        self.assertEqual(ran, [])

    def test_a_hazard_is_exactly_bytes(self) -> None:
        cells = _report.Cells(self.library, self.circuit, self.descriptor, TechError)
        hazard = signoff_pb2.TapContacts()
        with self.assertRaises(TypeError):
            cells.tap_contacts(cast(Any, hazard), False)
        with self.assertRaises(TypeError):
            cells.tap_contacts(hazard.SerializeToString(), cast(Any, 0))
        with self.assertRaises(TypeError):
            cells.butted_taps(cast(Any, bytearray()))
        self.assertEqual(cells.tap_contacts(hazard.SerializeToString(), False), [])

    def test_a_worker_s_failed_check_is_released_on_another_thread(self) -> None:
        """A check that fails in a worker thread, whose error's traceback
        holds the cells, released on the main thread: released as any
        object is, with nothing unraisable, as the cells are shared across
        threads."""
        descriptor = pdk_lib.load("gf180mcuD").descriptor
        broken = type(descriptor)()
        broken.CopyFrom(descriptor)
        del broken.signoff.tap_distance.limits.rules[:]
        library, package = self._transistor()

        def failing() -> None:
            cells = _report.Cells(
                library, package, broken.SerializeToString(), TechError
            )
            cells.tap_distance()

        recorded: list[object] = []
        hook = sys.unraisablehook
        sys.unraisablehook = recorded.append
        try:
            with ThreadPoolExecutor(max_workers=1) as worker:
                future = worker.submit(failing)
                with self.assertRaises(TechError):
                    future.result()
            del future
            gc.collect()
        finally:
            sys.unraisablehook = hook
        self.assertEqual(recorded, [])

    def _transistor(self) -> tuple[bytes, bytes]:
        """An NMOS finger in the top's own drawing, and its circuit."""
        cell = Cell("top")
        for layer, r, net in (
            ("diff", Rect(0, 0, 500, 1000), "s"),
            ("diff", Rect(500, 0, 700, 1000), ""),
            ("diff", Rect(700, 0, 1200, 1000), "d"),
            ("poly", Rect(500, -300, 700, 1300), "g"),
        ):
            cell.add(layer, r, net)
        cell.freeze()
        package = circuit_pb2.Package(top="top")
        mosfet = package.modules.add(name="top").netlist.devices.add(name="M1").mosfet
        mosfet.d, mosfet.g, mosfet.s, mosfet.b = "d", "g", "s", "s"
        mosfet.device_class = "core"
        mosfet.finger_width_nm, mosfet.length_nm = 1000, 200
        mosfet.fingers = mosfet.multiplier = 1
        return cell.library(
            "gf180mcuD"
        ).SerializeToString(), package.SerializeToString()

    def test_a_missing_rule_raises_the_class_given(self) -> None:
        descriptor = pdk_lib.load("gf180mcuD").descriptor
        broken = type(descriptor)()
        broken.CopyFrom(descriptor)
        broken.signoff.tap_distance.limits.rules.add(device_class="core")
        del broken.signoff.tap_distance.limits.rules[:]
        broken.signoff.tap_distance.limits.SetInParent()
        cell = Cell("top")
        for layer, r, net in (
            ("diff", Rect(0, 0, 500, 1000), "s"),
            ("diff", Rect(500, 0, 700, 1000), ""),
            ("diff", Rect(700, 0, 1200, 1000), "d"),
            ("poly", Rect(500, -300, 700, 1300), "g"),
        ):
            cell.add(layer, r, net)
        cell.freeze()
        package = circuit_pb2.Package(top="top")
        mosfet = package.modules.add(name="top").netlist.devices.add(name="M1").mosfet
        mosfet.d, mosfet.g, mosfet.s, mosfet.b = "d", "g", "s", "s"
        mosfet.device_class = "core"
        mosfet.finger_width_nm, mosfet.length_nm = 1000, 200
        mosfet.fingers = mosfet.multiplier = 1
        cells = _report.Cells(
            cell.library("gf180mcuD").SerializeToString(),
            package.SerializeToString(),
            broken.SerializeToString(),
            TechError,
        )
        with self.assertRaises(TechError) as raised:
            cells.tap_distance()
        python = pdk_lib.load("gf180mcuD")
        with self.assertRaises(TechError) as base:
            tap_distance.findings(
                cell, package, Tech(dataclasses.replace(python, descriptor=broken))
            )
        self.assertEqual(str(raised.exception), str(base.exception))


if __name__ == "__main__":
    unittest.main()
