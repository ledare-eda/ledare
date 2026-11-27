"""Tests entering.py: an activity's period, and where the check takes
currents; and the binding of inlets.py's `inlets_of` to the crate, what it
reads of the Python and how, which goes with the binding. Where the
devices' currents enter their nets is the crate's entering_cases_tests.rs's
(this file's cases until the network's third tests-move MR)."""

from __future__ import annotations

import dataclasses
import unittest
from collections.abc import Sequence

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.layout import fingers
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.pdk import pdk_pb2
from ledare.signoff.electromigration import _network
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import (
    Waveforms,
)
from ledare.signoff.electromigration.inlets import inlets_of
from ledare.signoff.electromigration.shapes import (
    ElectromigrationError,
    Flat,
)
from ledare.signoff.electromigration.testing import (
    GF180,
    TECH,
    TT,
)


class EnteringTest(unittest.TestCase):
    """Where the devices' currents enter their nets."""

    def test_a_period_outside_the_transient(self) -> None:
        times = np.array([0.0, 1e-9, 2e-9])
        currents = {"M1": {"d": np.zeros(3)}}
        found = Waveforms.over(times, currents, 1e-9, 2e-9)
        self.assertEqual(found.times.tolist(), [1e-9, 2e-9])
        for start, stop in ((-1e-9, 2e-9), (1e-9, 3e-9), (2e-9, 2e-9)):
            with self.subTest(start=start, stop=stop):
                with self.assertRaisesRegex(
                    ElectromigrationError,
                    "isn't within the transient's 0 s to 2e-09 s",
                ):
                    Waveforms.over(times, currents, start, stop)


class PartsTest(unittest.TestCase):
    """What the check reads of the currents, and how it finds where they
    enter."""

    def test_where_the_check_takes_currents(self) -> None:
        self.assertEqual(At("midway", TT).describe(), f"midway at {TT}")
        self.assertEqual(At("midway", "").describe(), "midway")

    def test_a_period_interpolated_at_its_start(self) -> None:
        """The period's currents from its start, each interpolated there,
        to the transient's last time."""
        found = Waveforms.over(
            np.array([0.0, 1.0, 2.0]),
            {"M1": {"d": np.array([0.0, 2.0, 4.0]), "s": np.array([1.0, 1.0, -1.0])}},
            0.5,
            2.0,
        )
        self.assertEqual(found.times.tolist(), [0.5, 1.0, 2.0])
        self.assertEqual(found.currents["M1"]["d"].tolist(), [1.0, 2.0, 4.0])
        self.assertEqual(found.currents["M1"]["s"].tolist(), [1.0, 1.0, -1.0])


def _bare(name: str = "top") -> tuple[Cell, circuit_pb2.Package]:
    """An open cell, and a circuit of its module, of no devices yet."""
    package = circuit_pb2.Package(top=name)
    package.modules.add(name=name).netlist.SetInParent()
    return Cell(name), package


def _finger(cell: Cell, package: circuit_pb2.Package) -> None:
    """A MOSFET of one finger, 0.1 by 0.4 um, its gate of g, and its
    circuit."""
    cell.add("diff", Rect(0, 0, 100, 400), "s")
    cell.add("diff", Rect(100, 0, 200, 400))
    cell.add("diff", Rect(200, 0, 300, 400), "d")
    cell.add("poly", Rect(100, -100, 200, 500), "g")
    mosfet = package.modules[0].netlist.devices.add(name="M1").mosfet
    mosfet.d, mosfet.g, mosfet.s, mosfet.b = "d", "g", "s", "vss"
    mosfet.polarity = circuit_pb2.NMOS
    mosfet.finger_width_nm, mosfet.length_nm = 400, 100
    mosfet.fingers = mosfet.multiplier = 1


def _inlets(given: Sequence[object]) -> Sequence[object]:
    """The binding's inlets of `given`, its arguments but the flags and
    the error's class, without poly or held heads."""
    shapes, paths, walk, package, ends, found, refused, rules, holds, junctions = given
    return _network.inlets(
        shapes,
        paths,
        walk,
        package,
        ends,
        found,
        refused,
        rules,
        holds,
        junctions,
        False,
        False,
        ElectromigrationError,
    )[0]


class ReadAsTheirsTest(unittest.TestCase):
    """The crate reads what the Python's `inlets_of` read, at its point:
    the caller's flat geometry, its `Tech`'s rules, and the names only
    where the Python read them."""

    def test_what_the_python_never_read_raises_nothing_before_it(self) -> None:
        """A shape that the inlets don't read stops none of what they
        raise before it: a resistor body without heads beside metal of
        another source; a missing finger beside metal on a net that isn't
        text, which raises only where the strips are found."""
        cell, package = _bare()
        cell.add("m1", Rect(0, 0, 500, 500), "a", source=99)
        self.assertEqual(inlets_of(Flat.of(cell, package), package, TECH).inlets, [])
        cell.add("resistor", Rect(0, 0, 500, 500))
        with self.assertRaisesRegex(ElectromigrationError, "^the resistor body at "):
            inlets_of(Flat.of(cell, package), package, TECH)
        cell, package = _bare()
        cell.add("m1", Rect(-1, -1, 1, 1), "n\ud800")
        with self.assertRaises(UnicodeEncodeError):
            inlets_of(Flat.of(cell, package), package, TECH)
        bare, package = _bare()
        bare.add("m1", Rect(-1, -1, 1, 1), "n\ud800")
        package.modules[0].netlist.devices.add(name="M1").mosfet.fingers = 1
        package.modules[0].netlist.devices[0].mosfet.multiplier = 1
        with self.assertRaises(fingers.FingerError):
            inlets_of(Flat.of(bare, package), package, TECH)

    def test_what_the_caller_captured(self) -> None:
        """The cell as its `Flat` read it, not as drawn since; and the
        rules as its `Tech` read them, not its descriptor's since."""
        cell, package = _bare()
        flat = Flat.of(cell, package)
        cell.add("resistor", Rect(0, 0, 100, 500))
        self.assertEqual(inlets_of(flat, package, TECH).inlets, [])
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(TECH.pdk.descriptor)
        tech = Tech(dataclasses.replace(GF180, descriptor=descriptor))
        descriptor.ClearField("layout")
        cell, package = _bare()
        cell.add("resistor", Rect(0, 0, 10, 10))
        with self.assertRaisesRegex(ElectromigrationError, "^the resistor body at "):
            inlets_of(Flat.of(cell, package), package, tech)
        # A finger drawn after `Flat.of`: its diffusion is no shape of the
        # flat cell, whose region the Python looked up first, its source's.
        cell, package = _bare()
        flat = Flat.of(cell, package)
        _finger(cell, package)
        with self.assertRaises(KeyError) as raised:
            inlets_of(flat, package, TECH)
        self.assertEqual(raised.exception.args, (0,))

    def test_the_binding_reads_exact_types_and_runs_no_python(self) -> None:
        """What the binding is given is read by its exact type, before
        anything is read of it: a list's or a dict's subclass is refused
        unread, its methods never run."""
        ran: list[str] = []

        class Listed(list):
            def __iter__(self):  # noqa: ANN204
                ran.append("__iter__")
                return super().__iter__()

        class Keyed(dict):
            def __getitem__(self, key):  # noqa: ANN001, ANN204
                ran.append("__getitem__")
                return super().__getitem__(key)

        cell, package = _bare()
        flat = Flat.of(cell, package)
        given = [
            [],
            [],
            [("", cell.name)],
            package.SerializeToString(),
            {},
            [],
            None,
            TECH.rules.SerializeToString(),
            [],
            [],
        ]
        self.assertEqual(_inlets(given), [])
        for k, (wrong, kind) in {
            0: (Listed(), "a list"),
            1: (Listed(), "a list"),
            4: (Keyed(), "a dict"),
            3: (bytearray(), "bytes"),
            6: ("no", "an exception or None"),
        }.items():
            with self.subTest(k):
                refused = list(given)
                refused[k] = wrong
                with self.assertRaisesRegex(TypeError, f"must be {kind}, not"):
                    _inlets(refused)
        self.assertEqual(ran, [])
        del flat


if __name__ == "__main__":
    unittest.main()
