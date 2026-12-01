# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Verifies that a measurement type declared outside `//ledare:internal` builds,
describes itself, and runs `plan` and `extract` through the public harness."""

from __future__ import annotations

import os
import unittest

from framework_tests.public_api.dc_offset_pb2 import (
    DcOffsetParameters,
    DcOffsetResult,
)
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim.compile import compile_pb2
from ledare.spec.measurements import (
    description_pb2,
    figure_pb2,
    harness,
    protocol,
    protocol_pb2,
    roles_pb2,
)
from ledare.spec.measurements.testing import testing

_PROGRAM = os.environ["MEASUREMENT_PROGRAM_RLOCATION"]
_DESCRIPTION = os.environ["MEASUREMENT_DESCRIPTION_RLOCATION"]


def _view() -> protocol_pb2.FixtureView:
    return protocol_pb2.FixtureView(
        nets=["in", "out"],
        ground="gnd",
        sources=[
            protocol_pb2.Source(
                name="VIN",
                p="in",
                n="gnd",
                value=circuit_pb2.SourceValue(dc=0.6),
            )
        ],
    )


def _parameters() -> DcOffsetParameters:
    return DcOffsetParameters(
        output=roles_pb2.Net(name="out"),
        input=roles_pb2.Source(name="VIN"),
        target=Quantity(value=1.0, unit="V"),
    )


class PublicApiMeasurementTest(unittest.TestCase):
    def test_description(self) -> None:
        description = description_pb2.Description.FromString(
            harness.program(_DESCRIPTION).read_bytes()
        )
        self.assertEqual(description.type, "DcOffset")
        self.assertEqual(description.parameters, "public_api_tests.DcOffsetParameters")
        self.assertEqual(description.result, "public_api_tests.DcOffsetResult")
        self.assertFalse(description.search)

    def test_plan_and_extract_through_harness(self) -> None:
        executable = harness.program(_PROGRAM)
        planned_responses = harness.run(
            executable,
            protocol_pb2.Requests(
                views={"bench": _view()},
                requests=[
                    protocol_pb2.Request(
                        id="call/0",
                        parameters=protocol.pack(_parameters()),
                        fixture="bench",
                        plan=protocol_pb2.Plan(),
                    )
                ],
            ),
        )
        (planned,) = planned_responses.responses
        self.assertEqual(planned.WhichOneof("outcome"), "planned")
        (sim,) = planned.planned.plans
        self.assertIsInstance(sim, compile_pb2.Simulation)
        (analysis,) = sim.analyses
        self.assertIsInstance(analysis, compile_pb2.Analysis)
        self.assertEqual(analysis.WhichOneof("kind"), "op")
        (driven,) = sim.drives
        self.assertIsInstance(driven, compile_pb2.Drive)
        self.assertEqual(driven.source, "VIN")
        self.assertAlmostEqual(driven.value.dc, 0.8)

        # Public `compile_py_pb2` also lets external tests construct plan
        # messages directly (e.g. `Tran.Method`).
        tran_plan = compile_pb2.Simulation(
            analyses=[
                compile_pb2.Analysis(
                    tran=compile_pb2.Tran(
                        step=Quantity(value=1e-9, unit="s"),
                        stop=Quantity(value=1e-6, unit="s"),
                        method=compile_pb2.Tran.TRAPEZOIDAL,
                    )
                )
            ]
        )
        self.assertEqual(
            tran_plan.analyses[0].tran.method, compile_pb2.Tran.TRAPEZOIDAL
        )

        extracted_responses = harness.run(
            executable,
            protocol_pb2.Requests(
                views={"bench": _view()},
                requests=[
                    protocol_pb2.Request(
                        id="call/0",
                        parameters=protocol.pack(_parameters()),
                        fixture="bench",
                        extract=protocol_pb2.Extract(
                            results=[
                                protocol_pb2.SimulationResult(
                                    analyses=[
                                        protocol_pb2.AnalysisResult(
                                            ground="gnd",
                                            sweep=protocol_pb2.Series(real=[0.0]),
                                            voltages=[
                                                protocol_pb2.Named(
                                                    name="out",
                                                    values=protocol_pb2.Series(
                                                        real=[1.025]
                                                    ),
                                                )
                                            ],
                                        )
                                    ]
                                )
                            ]
                        ),
                    )
                ],
            ),
        )
        (extracted,) = extracted_responses.responses
        self.assertEqual(extracted.WhichOneof("outcome"), "result", extracted)
        result = protocol.unpack(extracted.result, DcOffsetResult)
        self.assertAlmostEqual(value_in(result.offset, "V"), 0.025)

        sim_results = [
            protocol_pb2.SimulationResult(
                analyses=[
                    protocol_pb2.AnalysisResult(
                        ground="gnd",
                        sweep=protocol_pb2.Series(real=[0.0]),
                        voltages=[
                            protocol_pb2.Named(
                                name="out",
                                values=protocol_pb2.Series(real=[1.025]),
                            )
                        ],
                    )
                ]
            )
        ]
        shown_responses = harness.run(
            executable,
            protocol_pb2.Requests(
                views={"bench": _view()},
                requests=[
                    protocol_pb2.Request(
                        id="call/0",
                        parameters=protocol.pack(_parameters()),
                        fixture="bench",
                        show=protocol_pb2.Show(
                            results=sim_results,
                            result=extracted.result,
                        ),
                    )
                ],
            ),
        )
        (shown_response,) = shown_responses.responses
        self.assertEqual(shown_response.WhichOneof("outcome"), "figure", shown_response)
        self.assertIsInstance(shown_response.figure, figure_pb2.Figure)
        self.assertEqual(len(shown_response.figure.panels), 1)
        self.assertEqual(shown_response.figure.panels[0].markers[0].field, "offset")

    def test_simulated_through_testing_facade(self) -> None:
        netlist = testing.Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VIN", testing.parts.vsource(0.6), p="in", n="gnd")
        netlist.add("R1", testing.parts.resistor(1e3), a="in", b="out")
        netlist.add("R2", testing.parts.resistor(1e3), a="out", b="gnd")
        bench = netlist.build("divider", [testing.ground("gnd")])

        # DcOffset drives VIN to 0.6 + 0.2 = 0.8 V, so divider mid is 0.4 V,
        # giving offset = 0.4 - 1.0 = -0.6 V.
        packed, figure = testing.shown(_PROGRAM, _parameters(), bench)
        result = protocol.unpack(packed, DcOffsetResult)
        self.assertAlmostEqual(value_in(result.offset, "V"), -0.6, places=6)
        self.assertEqual(len(figure.panels), 1)

        # `call()` fills in the default fixture name when `request.fixture` is empty.
        plan_resp = testing.call(
            _PROGRAM,
            bench,
            protocol_pb2.Request(
                id="plan",
                parameters=protocol.pack(_parameters()),
                plan=protocol_pb2.Plan(),
            ),
        )
        self.assertEqual(plan_resp.WhichOneof("outcome"), "planned", plan_resp)


if __name__ == "__main__":
    unittest.main()
