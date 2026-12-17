# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests symmetry_readings.py: the extracted netlist through the readings'
file, every card, comment and line of the extraction's typed result, as
the card writer writes its text; the
calibration's operating point and units through it, each spread looked up
as the calibration's own reduction looks it up, and refused as it refuses
one that it didn't calibrate; why the drops go unchecked, as the
calibration says it (calibration.rs's `drops_unchecked`); the
calibration's values, read of protobuf's
maps, the same bytes in every process; and symmetry intents that the check
can't read, refused in process before the netlist is read, as the
report's program refuses them.

The readings' action's program is Rust, ledare/signoff/symmetry:read,
whose order of refusals, of a netlist not named as the schematic, of a
calibration that it can't reduce and of intents that the check can't read,
its own tests hold (read_tests.rs and
ledare/signoff/measure/symmetry_readings_tests.rs)."""

from __future__ import annotations

import struct
import unittest
from typing import Any

from ledare.circuit import circuit_pb2, extraction_testing
from ledare.circuit.symmetry import SymmetryError
from ledare.layout import cell_pb2
from ledare.pdk import testing as pdk_testing
from ledare.signoff import fresh_processes
from ledare.signoff.symmetry import mirror, symmetry_program
from ledare.signoff.symmetry.symmetry_readings import (
    Calibration,
    SymmetryReadings,
    calibration_part,
    declared_part,
    drops_unchecked,
    in_process,
    netlist_of,
)
from ledare.signoff.symmetry.symmetry_readings_pb2 import (
    SymmetryReadings as Message,
)
from ledare.spec import spec as spec_lib
from ledare.spec.spec import Spec

GF180 = pdk_testing.load("gf180mcuD")

# As the extraction writes a block on gf180mcuD: the marks of its fields,
# Magic's comments before the subcircuit, a `.subckt` card on two lines,
# cards with end comments and a comment between them, and a comment after
# `.ends`.
_EXTRACTED = """\
* ledare: extracted from the GDS with sha256 5c1e
* ledare: device X0 at 0 0
* ledare: own fill 0 squares, 0 stated exclusions
* NGSPICE file created from dut.ext - technology: gf180mcuD

.subckt dut a y vdd
+ vss b0
X0 y a.t1 vss vss nfet_03v3 ad=0.26p pd=1.52u w=1u l=0.5u nrd=0.164556 sa=6.56e-06
R0 a a.t1 2.0
* between the cards
C1 XX1.mid vss 0.0597004f ; **FLOATING
C2 y vss 1.2e-05f
.ends
* after it
"""


def _bits(value: float) -> bytes:
    return struct.pack("<d", value)


def _text(netlist: Message.Netlist) -> list[str]:
    """The lines of the text of `netlist`, as the readings record it: its
    head, its `.subckt` card's lines, its cards and comments, its `.ends`
    card and the lines after it."""
    lines = list(netlist.head)
    pins = list(netlist.pins)
    for index, width in enumerate(netlist.widths):
        taken, pins = pins[:width], pins[width:]
        lead = [".subckt", netlist.subckt] if index == 0 else ["+"]
        lines.append(" ".join([*lead, *taken]))
    for item in netlist.body:
        if item.HasField("card"):
            lines.append(" ".join(item.card.words) + item.card.comment)
        else:
            lines.append(item.comment)
    return [*lines, " ".join(netlist.ends), *netlist.tail]


class NetlistTest(unittest.TestCase):
    def test_the_netlist_through_its_file(self) -> None:
        """The netlist that the readings record of the extraction's typed
        result, read back, is the text that the extraction writes of it,
        each card at its line."""
        extraction = extraction_testing.extraction(_EXTRACTED, GF180)
        found = Message(netlist=netlist_of(extraction))
        read_back = SymmetryReadings(Message.FromString(found.SerializeToString()))
        lines = _text(read_back.netlist)
        self.assertEqual("\n".join(lines), _EXTRACTED)
        self.assertEqual(list(read_back.netlist.widths), [3, 2])
        cards = [item.card for item in read_back.netlist.body if item.HasField("card")]
        self.assertEqual(len(cards), 4)
        for card in cards:
            self.assertEqual(lines[card.line - 1], " ".join(card.words) + card.comment)
        self.assertIn(
            "* between the cards", [item.comment for item in read_back.netlist.body]
        )


class _Declaring(Spec[Any, Any], no_activity="a fixture that doesn't switch"):
    """A spec that declares a typical DC state."""

    @spec_lib.operating_point(typical=True)
    def fed(self, condition: Any) -> Any:
        raise AssertionError("reading what the spec declares builds nothing")


class _Refusing(
    Spec[Any, Any],
    no_operating_point="a fixture that has none",
    no_activity="a fixture that doesn't switch",
):
    """A spec that refuses DC states."""


class DeclaredTest(unittest.TestCase):
    def test_as_operating_point_says_it(self) -> None:
        """What the spec says of its typical DC state, and why the drops go
        unchecked without one, as calibration.rs's `drops_unchecked` says
        it, of a block without a spec, of one that refuses DC states
        and of one that declares them."""
        for spec_class, state, without in (
            (
                None,
                None,
                "the block has no spec, which would declare its DC states",
            ),
            (
                _Refusing,
                None,
                "the block's spec refuses DC states: a fixture that has none",
            ),
            (
                _Declaring,
                "fed",
                "the block's spec declares DC states, but none was measured",
            ),
        ):
            with self.subTest(spec=spec_class.__name__ if spec_class else None):
                found = Message()
                declared_part(spec_class, found)
                readings = SymmetryReadings(
                    Message.FromString(found.SerializeToString())
                )
                self.assertEqual(readings.typical_state, state)
                self.assertEqual(readings.without, without)
        self.assertEqual(drops_unchecked(False, None), mirror.NO_SPEC)


class CalibrationTest(unittest.TestCase):
    def test_the_calibration_through_its_file(self) -> None:
        """The operating point's currents and voltages, each device and
        terminal by its name, whatever the reduction's order, each
        MOSFET unit's spread by unit and current and each passive unit's,
        every double's bits kept; a unit that the calibration didn't measure
        refused as `collect` refuses it."""
        unit = circuit_pb2.Mosfet(finger_width_nm=1000, length_nm=500, fingers=2)
        other = circuit_pb2.Mosfet(finger_width_nm=2000, length_nm=500)
        resistor = circuit_pb2.Device(name="R1")
        resistor.pdk_resistor.cell = "ppolyf_u_1k"
        passive = mirror.PassiveUnit(0.1 + 0.2, 1e3 / 3, "with Ledare's estimate")
        found = Calibration(
            True,
            {"M2": {"s": 1e-300, "d": 5e-6}, "M1": {"d": 5e-6, "s": -5e-6}},
            {"M2": {"d": 1.0 / 3.0}},
            {(unit.SerializeToString(deterministic=True), 5e-6): 2.0**-1074},
            {resistor.SerializeToString(deterministic=True): passive},
        )
        message = Message()
        calibration_part(found, message)
        readings = SymmetryReadings(Message.FromString(message.SerializeToString()))
        operating = readings.operating
        assert operating is not None
        self.assertEqual(list(operating.currents), ["M1", "M2"])
        self.assertEqual(list(operating.currents["M2"]), ["d", "s"])
        self.assertEqual(_bits(operating.currents["M2"]["s"]), _bits(1e-300))
        self.assertEqual(operating.voltages, {"M2": {"d": 1.0 / 3.0}})
        self.assertEqual(_bits(operating.unit_sigma(unit, 5e-6)), _bits(2.0**-1074))
        with self.assertRaises(KeyError):
            operating.unit_sigma(other, 5e-6)
        units = readings.units
        assert units is not None
        self.assertEqual(units(resistor), passive)
        with self.assertRaisesRegex(ValueError, "^the calibration has no units of R2$"):
            units(circuit_pb2.Device(name="R2"))
        uncalibrated = SymmetryReadings(Message())
        self.assertEqual((uncalibrated.operating, uncalibrated.units), (None, None))
        alone = Message()
        calibration_part(Calibration(False, {}, {}, {}, {}), alone)
        self.assertIsNone(SymmetryReadings(alone).operating)
        self.assertIsNotNone(SymmetryReadings(alone).units)

    def test_in_process(self) -> None:
        """A sweep's readings, of the extraction's typed result and its
        spec, give the operating point and the units that it gives them."""
        extraction = extraction_testing.extraction(_EXTRACTED, GF180)
        operating = mirror.OperatingPoint({}, lambda unit, amperes: 1e-3)
        readings = in_process(extraction, _Declaring, operating, None)
        self.assertIs(readings.operating, operating)
        self.assertIsNone(readings.units)
        self.assertEqual(readings.typical_state, "fed")
        self.assertEqual(readings.netlist, netlist_of(extraction))


# A child process's code: a calibration's currents and voltages read of a
# plan's maps, as `calibration.reduce` reads them, through the readings'
# encoding; it prints the readings' digest.
_CALIBRATION_IN_A_PROCESS = """
import hashlib
from ledare.signoff.symmetry import calibration_pb2
from ledare.signoff.symmetry.symmetry_readings import Calibration, calibration_part
from ledare.signoff.symmetry.symmetry_readings_pb2 import SymmetryReadings
written = calibration_pb2.CalibrationPlan(has_operating_point=True)
for device in range(40):
    for number, terminal in enumerate("dgsb"):
        written.currents[f"M{device}"].amperes[terminal] = device + number / 8
        written.voltages[f"M{device}"].volts[terminal] = device - number / 8
plan = calibration_pb2.CalibrationPlan.FromString(written.SerializeToString())
found = SymmetryReadings()
calibration_part(
    Calibration(
        True,
        {d: dict(t.amperes) for d, t in plan.currents.items()},
        {d: dict(t.volts) for d, t in plan.voltages.items()},
        {},
        {},
    ),
    found,
)
print(hashlib.sha256(found.SerializeToString(deterministic=True)).hexdigest())
"""


class OrderTest(unittest.TestCase):
    def test_the_same_bytes_in_every_process(self) -> None:
        """A calibration's currents and voltages, which the reduction reads
        of a plan's maps, whose order protobuf draws in each process, are
        the same readings' bytes in every process, each device and
        terminal by its name."""
        self.assertEqual(
            len(set(fresh_processes.printed(_CALIBRATION_IN_A_PROCESS))), 1
        )
        found = Message()
        calibration_part(
            Calibration(True, {"M2": {"s": 1.0, "d": 2.0}, "M1": {}}, {}, {}, {}),
            found,
        )
        self.assertEqual(
            [(item.device, list(item.terminals)) for item in found.currents],
            [("M1", []), ("M2", ["d", "s"])],
        )
        self.assertEqual(list(found.currents[1].values), [2.0, 1.0])


class ErrorOrderTest(unittest.TestCase):
    def test_the_intents_refused_before_the_netlist_is_read(self) -> None:
        """A circuit whose symmetric pair is a device paired with itself is
        refused (`SymmetryError`) in process before the readings are
        written, as the report's program refuses it."""
        extraction = extraction_testing.extraction(
            "* ledare: extracted from the GDS with sha256 123\n"
            ".subckt dut a b\nR0 a b 4700\n.ends\n",
            GF180,
        )
        package = circuit_pb2.Package(top="dut")
        module = package.modules.add(name="dut")
        module.netlist.intents.add().symmetry.SetInParent()
        module.netlist.intents[0].symmetry.a = "M1"
        module.netlist.intents[0].symmetry.b = "M1"
        with self.assertRaisesRegex(SymmetryError, "^dut: M1 is paired with itself$"):
            symmetry_program.symmetry_report(
                GF180, extraction, package, spec_class=None
            )
        # Before the cells are read too: of cells of another block, the
        # intents' refusal; of the circuit's intents alone, the cells'.
        other = cell_pb2.Library(top="other", pdk=GF180.name)
        other.cells.add(name="other").geometry.SetInParent()
        with self.assertRaisesRegex(SymmetryError, "^dut: M1 is paired with itself$"):
            symmetry_program.symmetry_report(
                GF180,
                extraction,
                package,
                spec_class=None,
                cells=other.SerializeToString(),
            )
        del module.netlist.intents[:]
        with self.assertRaisesRegex(
            ValueError,
            "^the layout's cells: they are of other, not of the circuit's top "
            "module, dut$",
        ):
            symmetry_program.symmetry_report(
                GF180,
                extraction,
                package,
                spec_class=None,
                cells=other.SerializeToString(),
            )


if __name__ == "__main__":
    unittest.main()
