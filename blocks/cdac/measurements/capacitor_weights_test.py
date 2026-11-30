# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""CapacitorWeights (capacitor_weights.py): its arithmetic, the DNL and INL
of an array's bits' weights, and the weights, run as its program on an
ideal array of its own: `_C` and `2 * _C` for its two bits and `_C` for
its dummy LSB, from `top` to each bottom plate, and `_CP` from `top` to
ground, its top plate driven by a source of `_AC` volts of AC.

A bit's weight is C_k / (4 C + C_P), the array's capacitance 4 C and the
top plate's parasitic C_P, so that the gain is 4 C / (4 C + C_P); and the
bits, a binary array's, step alike, so that every DNL and INL is 0.
"""

from __future__ import annotations

import os
import unittest

import numpy as np

from blocks.cdac.measurements.capacitor_weights import CapacitorWeights, nonlinearity
from blocks.cdac.measurements.capacitor_weights_pb2 import (
    CapacitorWeightsParameters,
    CapacitorWeightsResult,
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
from ledare.spec.measurements.figure_pb2 import CurveKind, Figure, Side
from ledare.spec.measurements.framework.compile_rust import compile_responses
from ledare.spec.measurements.framework.decode import fixture_view, simulation_result
from ledare.spec.measurements.framework.protocol import (
    condition_proto,
    fixture_proto,
)
from ledare.spec.measurements.harness import program, run
from ledare.spec.measurements.measurement_type import Ac, Fixture, RoleError
from ledare.spec.measurements.protocol import (
    pack,
    unpack,
)
from ledare.spec.measurements.roles_pb2 import Source

_PDK = pdk_lib.load("gf180mcuD")
_PROGRAM = os.environ["MEASUREMENT_PROGRAM_RLOCATION"]

_C = 50e-15
_CP = 20e-15
_AC = 2.0
_FREQUENCY_HZ = 1e6


def _array(*, ac: float = _AC, plate_ac: float = 0.0, b1: float = 2 * _C) -> Block:
    """The ideal array, its top plate driven by VTOP at 0 V and `ac` of
    AC, its first bit's plate held by a source of `plate_ac`, and its MSB
    capacitor `b1`."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VTOP", parts.vsource(0.0, ac=ac), p="top", n="gnd")
    for name, capacitance in (("b0", _C), ("b1", b1), ("bd", _C)):
        netlist.add(f"C{name.upper()}", parts.capacitor(capacitance), a="top", b=name)
        netlist.add(
            f"V{name.upper()}",
            parts.vsource(0.0, ac=plate_ac if name == "b0" else 0.0),
            p=name,
            n="gnd",
        )
    netlist.add("CP", parts.capacitor(_CP), a="top", b="gnd")
    return netlist.build("array", [ground("gnd")])


def _parameters(
    plates: tuple[str, ...] = ("VB0", "VB1", "VBD"),
) -> CapacitorWeightsParameters:
    return CapacitorWeightsParameters(
        top=Source(name="VTOP"),
        plates=[Source(name=name) for name in plates],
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
        views={"array": fixture_view(fixture, _PDK.descriptor)},
        requests=[request],
    )
    responses = run(program(_PROGRAM), requests)
    if request.WhichOneof("call") in ("plan", "advance"):
        assert condition is not None
        compile_inputs = protocol_pb2.CompileInputs(
            pdk=_PDK.descriptor,
            fixtures={"array": fixture},
            calls=[
                protocol_pb2.CompileCall(
                    id=request.id,
                    fixture="array",
                    condition=condition_proto(condition),
                )
            ],
        )
        responses = compile_responses(compile_inputs, responses)
    (response,) = responses.responses
    return response


def _shown(testbench: Block) -> tuple[CapacitorWeightsResult, Figure]:
    """The program planning, simulating, extracting and showing `testbench`."""
    (condition,) = nominal.resolve(_PDK)
    planned = _call(
        testbench,
        protocol_pb2.Request(
            id="plan",
            parameters=pack(_parameters()),
            fixture="array",
            plan=protocol_pb2.Plan(),
        ),
        condition=condition,
    )
    ngspice, environment = _ngspice()
    fixture = fixture_proto(testbench)
    results = [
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
            fixture="array",
            extract=protocol_pb2.Extract(results=results),
        ),
    )
    assert extracted.WhichOneof("outcome") == "result", extracted
    shown = _call(
        testbench,
        protocol_pb2.Request(
            id="show",
            parameters=pack(_parameters()),
            fixture="array",
            show=protocol_pb2.Show(results=results, result=extracted.result),
        ),
    )
    assert shown.WhichOneof("outcome") == "figure", shown
    return unpack(extracted.result, CapacitorWeightsResult), shown.figure


def _measured(testbench: Block) -> CapacitorWeightsResult:
    """The program planning its simulation, the solver simulating it and
    the program extracting the result from its."""
    found, _ = _shown(testbench)
    return found


class NonlinearityTest(unittest.TestCase):
    def test_a_binary_array_steps_alike(self) -> None:
        dnl, inl = nonlinearity([1.0, 2.0, 4.0])
        np.testing.assert_allclose(dnl, np.zeros(7), atol=1e-15)
        np.testing.assert_allclose(inl, np.zeros(8), atol=1e-15)

    def test_a_heavier_msb_makes_its_step_and_the_levels_above_it_err(self) -> None:
        # Bits of 1, 2 and 4.7: the levels 0, 1, 2, 3, 4.7, 5.7, 6.7, 7.7,
        # the endpoint line's step 1.1, the average step 1.1.
        dnl, inl = nonlinearity([1.0, 2.0, 4.7])
        steps = np.array([1, 1, 1, 1.7, 1, 1, 1])
        np.testing.assert_allclose(dnl, steps / 1.1 - 1)
        levels = np.array([0, 1, 2, 3, 4.7, 5.7, 6.7, 7.7])
        np.testing.assert_allclose(inl, levels / 1.1 - np.arange(8), atol=1e-14)


class CapacitorWeightsTest(unittest.TestCase):
    def test_its_plan_is_one_point_at_its_frequency(self) -> None:
        planned = CapacitorWeights().plan(
            _parameters(), Fixture(fixture_view(fixture_proto(_array())))
        )
        self.assertEqual(planned.analyses, (Ac(_FREQUENCY_HZ, _FREQUENCY_HZ, 1),))
        self.assertEqual((planned.drives, planned.probes), ((), ()))

    def test_the_weights_of_an_ideal_array(self) -> None:
        found = _measured(_array())
        total = 4 * _C + _CP
        np.testing.assert_allclose(list(found.bits), [_C / total, 2 * _C / total])
        self.assertAlmostEqual(found.dummy / (_C / total), 1.0, places=9)
        # Per volt of the top plate's drive.
        self.assertAlmostEqual(value_in(found.array, "F") / (4 * _C), 1.0, places=9)
        self.assertAlmostEqual(value_in(found.parasitic, "F") / _CP, 1.0, places=6)
        self.assertAlmostEqual(value_in(found.gain, "V/V"), 4 * _C / total, places=9)
        self.assertAlmostEqual(value_in(found.capacitance, "F") / total, 1.0, places=9)
        # Its DNL by the code, code 0's 0, which no step reaches; its INL
        # by the code too.
        self.assertEqual(len(found.dnl), 4)
        self.assertEqual(len(found.inl), 4)
        self.assertEqual(found.dnl[0], Quantity(value=0.0, unit="LSB"))
        for figures in (found.dnl, found.dnl_magnitude, found.inl, found.inl_magnitude):
            for figure in figures:
                self.assertEqual(figure.unit, "LSB")
                self.assertAlmostEqual(figure.value, 0.0, places=9)

    def test_its_roles_are_refused_where_they_mean_nothing(self) -> None:
        for testbench, parameters, why in (
            (_array(ac=0.0), _parameters(), "VTOP drives no AC analysis of phase 0"),
            (_array(plate_ac=1.0), _parameters(), "VB0 drives an AC analysis"),
            (_array(), _parameters(("VB0",)), "at least two, and there are 1"),
        ):
            with self.subTest(why=why):
                with self.assertRaisesRegex(RoleError, why):
                    CapacitorWeights().plan(
                        parameters, Fixture(fixture_view(fixture_proto(testbench)))
                    )
        # A frequency of none.
        parameters = _parameters()
        parameters.frequency.value = 0.0
        with self.assertRaisesRegex(ValueError, "an AC analysis at 0 Hz"):
            CapacitorWeights().plan(
                parameters, Fixture(fixture_view(fixture_proto(_array())))
            )

    def test_show_through_program_matches_extract_and_lists_gaps(self) -> None:
        # Ideal array and a non-ideal one with a heavier MSB so DNL and INL
        # are non-zero (worst step at code 2, not code 1).
        for label, b1 in (("ideal", 2 * _C), ("heavier_msb", 2.4 * _C)):
            with self.subTest(array=label):
                found, shown = _shown(_array(b1=b1))
                self.assertFalse(shown.shared_x)
                self.assertEqual(len(shown.panels), 3)
                p_dnl, p_inl, p_wt = shown.panels
                self.assertEqual(
                    [(p.x.label, p.x.unit, p.y.label, p.y.unit) for p in shown.panels],
                    [
                        ("code", "1", "|DNL|", "LSB"),
                        ("code", "1", "|INL|", "LSB"),
                        ("plate", "1", "weight", "V/V"),
                    ],
                )
                # Panel 0: |DNL| points from code 1 only (code 0 omitted).
                self.assertEqual(p_dnl.curves[0].kind, CurveKind.POINTS)
                np.testing.assert_allclose(p_dnl.curves[0].x, [1.0, 2.0, 3.0])
                np.testing.assert_allclose(
                    p_dnl.curves[0].y,
                    [value_in(q, "LSB") for q in found.dnl_magnitude[1:]],
                )
                self.assertEqual(
                    [(m.field, m.key, m.x) for m in p_dnl.markers],
                    [("dnl_magnitude", str(k), float(k)) for k in range(1, 4)],
                )
                np.testing.assert_allclose(
                    [m.y for m in p_dnl.markers],
                    [value_in(q, "LSB") for q in found.dnl_magnitude[1:]],
                )
                # Panel 1: |INL| points for every code 0..3.
                self.assertEqual(p_inl.curves[0].kind, CurveKind.POINTS)
                np.testing.assert_allclose(p_inl.curves[0].x, [0.0, 1.0, 2.0, 3.0])
                np.testing.assert_allclose(
                    p_inl.curves[0].y,
                    [value_in(q, "LSB") for q in found.inl_magnitude],
                )
                self.assertEqual(
                    [(m.field, m.key, m.x) for m in p_inl.markers],
                    [("inl_magnitude", str(k), float(k)) for k in range(4)],
                )
                np.testing.assert_allclose(
                    [m.y for m in p_inl.markers],
                    [value_in(q, "LSB") for q in found.inl_magnitude],
                )
                # Panel 2: cumulative weight ending at gain, plus individual plate weights.
                self.assertEqual(
                    [(c.name, c.kind) for c in p_wt.curves],
                    [
                        ("cumulative weight", CurveKind.POINTS),
                        ("plate weight", CurveKind.POINTS),
                    ],
                )
                plate_weights = [*found.bits, found.dummy]
                np.testing.assert_allclose(p_wt.curves[0].x, [0.0, 1.0, 2.0])
                np.testing.assert_allclose(p_wt.curves[0].y, np.cumsum(plate_weights))
                np.testing.assert_allclose(p_wt.curves[1].x, [0.0, 1.0, 2.0])
                np.testing.assert_allclose(p_wt.curves[1].y, plate_weights)
                (gain_m,) = p_wt.markers
                self.assertEqual((gain_m.field, gain_m.label), ("gain", "gain"))
                self.assertAlmostEqual(gain_m.x, 2.0, places=12)
                self.assertAlmostEqual(gain_m.y, value_in(found.gain, "V/V"), places=12)
                self.assertEqual(
                    [(r.axis, r.value, r.label) for r in p_wt.references],
                    [(Side.Y, 1.0, "ideal 1 V/V")],
                )
                self.assertEqual(
                    [(f.field, f.panel, f.axis) for f in shown.fields],
                    [
                        ("dnl_magnitude", 0, Side.Y),
                        ("inl_magnitude", 1, Side.Y),
                        ("gain", 2, Side.Y),
                    ],
                )
                self.assertIn("no step reaches code 0", shown.caption)

        # Every Quantity field of CapacitorWeightsResult (singular and repeated)
        # is placed or explicitly listed here with why not.
        unplaced = {
            "array": "single top-plate capacitance scalar; no multi-point curve",
            "parasitic": "single parasitic capacitance scalar; its fractional attenuation is visible as 1 - gain",
            "capacitance": "single total load scalar (array + parasitic); a panel would repeat one number",
            "dnl": "signed DNL; the spec bounds dnl_magnitude, which panel 0 places on a non-negative axis",
            "inl": "signed INL; the spec bounds inl_magnitude, which panel 1 places on a non-negative axis",
        }
        descriptor = found.DESCRIPTOR
        assert descriptor is not None
        quantities = {
            f.name
            for f in descriptor.fields
            if f.message_type is not None
            and f.message_type.full_name == "ledare.Quantity"
        }
        self.assertEqual(quantities - {f.field for f in shown.fields}, set(unplaced))


if __name__ == "__main__":
    unittest.main()
