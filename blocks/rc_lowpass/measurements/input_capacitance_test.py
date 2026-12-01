# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""InputCapacitance (input_capacitance.py), run as its program, on a fixture
of its own whose capacitance its circuit gives: an ideal RC, `_R` into
`_C`, its input driven by a source of `_AC` volts.

The input's admittance is j w C / (1 + j w R C), w = 2 pi f, whose
imaginary part over w is C / (1 + (w R C)^2): at 1 MHz, a thousandth of
the cutoff, `_C` less 0.004 %, which the type reads per volt of its
source.
"""

from __future__ import annotations

import math
import os
import unittest

from blocks.rc_lowpass.measurements.input_capacitance import InputCapacitance
from blocks.rc_lowpass.measurements.input_capacitance_pb2 import (
    InputCapacitanceParameters,
    InputCapacitanceResult,
)
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity, value_in
from ledare.spec.measurements.measurement_type import Ac
from ledare.spec.measurements.protocol import unpack
from ledare.spec.measurements.roles_pb2 import Source
from ledare.spec.measurements.testing.testing import (
    Block,
    Netlist,
    fixture,
    ground,
    measured,
    parts,
    planned,
)

_PROGRAM = os.environ["MEASUREMENT_PROGRAM_RLOCATION"]

_R = 1e3
_C = 1e-12
_AC = 2.0
_FREQUENCY_HZ = 1e6


def _rc(*, ac: float = _AC, phase_degrees: float = 0.0) -> Block:
    """The RC, its input driven by VIN at 0 V and `ac` of AC."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add(
        "VIN",
        parts.vsource(0.0, ac=ac, ac_phase_degrees=phase_degrees),
        p="in",
        n="gnd",
    )
    netlist.add("R1", parts.resistor(_R), a="in", b="out")
    netlist.add("C1", parts.capacitor(_C), a="out", b="gnd")
    return netlist.build("rc", [ground("gnd")])


def _parameters() -> InputCapacitanceParameters:
    return InputCapacitanceParameters(
        source=Source(name="VIN"),
        frequency=Quantity(value=_FREQUENCY_HZ, unit="Hz"),
    )


def _measured(testbench: Block) -> InputCapacitanceResult:
    """The program planning its simulation, the solver simulating it and
    the program extracting the result from its."""
    return unpack(measured(_PROGRAM, _parameters(), testbench), InputCapacitanceResult)


class InputCapacitanceTest(unittest.TestCase):
    def test_its_plan_is_one_point_at_its_frequency(self) -> None:
        plan = InputCapacitance().plan(_parameters(), fixture(_rc()))
        self.assertEqual(plan.analyses, (Ac(_FREQUENCY_HZ, _FREQUENCY_HZ, 1),))

    def test_the_capacitance_of_an_rc(self) -> None:
        found = _measured(_rc())
        self.assertEqual(found.capacitance.unit, "F")
        w_rc = 2 * math.pi * _FREQUENCY_HZ * _R * _C
        self.assertAlmostEqual(
            value_in(found.capacitance, "F") / (_C / (1 + w_rc**2)), 1.0, places=9
        )

    def test_a_source_of_another_phase_is_refused(self) -> None:
        # Its current's imaginary part would be another figure's.
        response = planned(_PROGRAM, _parameters(), _rc(phase_degrees=90.0))
        self.assertEqual(response.WhichOneof("outcome"), "error")
        self.assertIn("VIN drives no AC analysis of phase 0", response.error)


if __name__ == "__main__":
    unittest.main()
