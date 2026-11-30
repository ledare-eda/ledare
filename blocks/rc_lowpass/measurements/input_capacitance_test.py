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
from collections.abc import Sequence

from blocks.rc_lowpass.measurements.input_capacitance import InputCapacitance
from blocks.rc_lowpass.measurements.input_capacitance_pb2 import (
    InputCapacitanceParameters,
    InputCapacitanceResult,
)
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.sim import kernel
from ledare.sim.simulator import _ngspice
from ledare.spec.conditions import Condition, nominal
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework.compile_rust import compile_responses
from ledare.spec.measurements.framework.decode import fixture_view, simulation_result
from ledare.spec.measurements.framework.protocol import (
    condition_proto,
    fixture_proto,
)
from ledare.spec.measurements.harness import program, run
from ledare.spec.measurements.measurement_type import Ac, Fixture
from ledare.spec.measurements.protocol import (
    pack,
    unpack,
)
from ledare.spec.measurements.roles_pb2 import Source

_PDK = pdk_lib.load("gf180mcuD")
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


def _call(
    testbench: Block,
    request: protocol_pb2.Request,
    *,
    condition: Condition | None = None,
) -> protocol_pb2.Response:
    """The program's response to `request`, of `testbench` as the fixture,
    compiling `plan` and `advance` responses through the deck compiler."""
    fixture = fixture_proto(testbench)
    requests = protocol_pb2.Requests(
        views={"rc": fixture_view(fixture, _PDK.descriptor)},
        requests=[request],
    )
    responses = run(program(_PROGRAM), requests)
    if request.WhichOneof("call") in ("plan", "advance"):
        assert condition is not None
        compile_inputs = protocol_pb2.CompileInputs(
            pdk=_PDK.descriptor,
            fixtures={"rc": fixture},
            calls=[
                protocol_pb2.CompileCall(
                    id=request.id,
                    fixture="rc",
                    condition=condition_proto(condition),
                )
            ],
        )
        responses = compile_responses(compile_inputs, responses)
    (response,) = responses.responses
    return response


def _measured(testbench: Block) -> InputCapacitanceResult:
    """The program planning its simulation, the solver simulating it and
    the program extracting the result from its."""
    (condition,) = nominal.resolve(_PDK)
    planned = _call(
        testbench,
        protocol_pb2.Request(
            id="plan",
            parameters=pack(_parameters()),
            fixture="rc",
            plan=protocol_pb2.Plan(),
        ),
        condition=condition,
    )
    ngspice, environment = _ngspice()
    fixture = fixture_proto(testbench)
    results: Sequence[protocol_pb2.SimulationResult] = [
        simulation_result(
            simulation.session,
            kernel.execute(
                simulation.request,
                pdk_lib.models_root(_PDK),
                ngspice,
                environment,
                timeout=60,
            ),
            fixture,
            _PDK.descriptor,
            simulation.probes,
        )
        for simulation in planned.planned.simulations
    ]
    extracted = _call(
        testbench,
        protocol_pb2.Request(
            id="extract",
            parameters=pack(_parameters()),
            fixture="rc",
            extract=protocol_pb2.Extract(results=results),
        ),
    )
    assert extracted.WhichOneof("outcome") == "result", extracted
    return unpack(extracted.result, InputCapacitanceResult)


class InputCapacitanceTest(unittest.TestCase):
    def test_its_plan_is_one_point_at_its_frequency(self) -> None:
        planned = InputCapacitance().plan(
            _parameters(), Fixture(fixture_view(fixture_proto(_rc())))
        )
        self.assertEqual(planned.analyses, (Ac(_FREQUENCY_HZ, _FREQUENCY_HZ, 1),))

    def test_the_capacitance_of_an_rc(self) -> None:
        found = _measured(_rc())
        self.assertEqual(found.capacitance.unit, "F")
        w_rc = 2 * math.pi * _FREQUENCY_HZ * _R * _C
        self.assertAlmostEqual(
            value_in(found.capacitance, "F") / (_C / (1 + w_rc**2)), 1.0, places=9
        )

    def test_a_source_of_another_phase_is_refused(self) -> None:
        # Its current's imaginary part would be another figure's.
        (condition,) = nominal.resolve(_PDK)
        response = _call(
            _rc(phase_degrees=90.0),
            protocol_pb2.Request(
                id="plan",
                parameters=pack(_parameters()),
                fixture="rc",
                plan=protocol_pb2.Plan(),
            ),
            condition=condition,
        )
        self.assertEqual(response.WhichOneof("outcome"), "error")
        self.assertIn("VIN drives no AC analysis of phase 0", response.error)


if __name__ == "__main__":
    unittest.main()
