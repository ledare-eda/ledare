# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""OutputCompliance (output_compliance.py): an output's span within a band
of its nominal current, the curve's points up to the stop, its plan and its
refusals, on a fixture of its own, without simulating."""

from __future__ import annotations

import os
import unittest

import numpy as np

from blocks.mirror_bank.measurements.output_compliance import (
    SWEEP_STEP_V,
    OutputCompliance,
    output_curve,
    span,
)
from blocks.mirror_bank.measurements.output_compliance_pb2 import (
    OutputComplianceParameters,
    OutputCurve,
)
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.sim import kernel
from ledare.sim.simulator import _ngspice
from ledare.spec.conditions import nominal
from ledare.spec.measurements import figure, protocol_pb2
from ledare.spec.measurements.figure_pb2 import Figure, Side
from ledare.spec.measurements.framework.compile_rust import compile_responses
from ledare.spec.measurements.framework.decode import fixture_view, simulation_result
from ledare.spec.measurements.framework.protocol import (
    condition_proto,
    fixture_proto,
)
from ledare.spec.measurements.harness import program, run
from ledare.spec.measurements.measurement_type import Dc, Fixture, Results, RoleError
from ledare.spec.measurements.protocol import (
    pack,
    unpack,
)
from ledare.spec.measurements.roles_pb2 import Source

_PDK = pdk_lib.load("gf180mcuD")
_PROGRAM = os.environ["MEASUREMENT_PROGRAM_RLOCATION"]


def _held() -> Block:
    """Two outputs held by VOUT through their ammeters, AA and AB, each
    loaded by a resistor."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VOUT", parts.vsource(0.0), p="vo", n="gnd")
    for name, net in (("AA", "outa"), ("AB", "outb")):
        netlist.add(name, parts.vsource(0.0), p="vo", n=net)
        netlist.add(f"R{net.upper()}", parts.resistor(1e5), a=net, b="gnd")
    return netlist.build("held", [ground("gnd")])


def _parameters(**changed: Quantity) -> OutputComplianceParameters:
    parameters = OutputComplianceParameters(
        ammeters=[Source(name="AA"), Source(name="AB")],
        weights=[Quantity(value=1, unit="1"), Quantity(value=2, unit="1")],
        swept=Source(name="VOUT"),
        stop=Quantity(value=1.8, unit="V"),
        reference=Quantity(value=5e-6, unit="A"),
        band=Quantity(value=0.025, unit="1"),
    )
    for name, value in changed.items():
        getattr(parameters, name).CopyFrom(value)
    return parameters


class SpanTest(unittest.TestCase):
    def test_the_band_is_found_about_half_the_sweep_and_interpolated(self) -> None:
        voltage = np.array([0.0, 0.5, 1.0, 1.5, 2.0])
        # Within 2.5 % of 1 from 0.5 V to 1.5 V, out at both ends.
        current = np.array([0.5, 0.98, 1.0, 1.02, 1.1])
        low, high = span(voltage, current, 1.0, 0.025)
        # Where the error, |i - 1| - 0.025, crosses 0: between 0 and 0.5 V,
        # from 0.475 to -0.005; between 1.5 and 2 V, from -0.005 to 0.075.
        self.assertAlmostEqual(low, 0.5 * 0.475 / 0.48)
        self.assertAlmostEqual(high, 1.5 + 0.5 * 0.005 / 0.08)

    def test_a_band_to_the_sweeps_ends_is_its_ends_and_outside_it_its_middle(
        self,
    ) -> None:
        voltage = np.array([0.0, 1.0, 2.0])
        self.assertEqual(
            span(voltage, np.array([1.0, 1.0, 1.0]), 1.0, 0.025), (0.0, 2.0)
        )
        self.assertEqual(
            span(voltage, np.array([1.0, 2.0, 1.0]), 1.0, 0.025), (1.0, 1.0)
        )

    def test_the_curve_keeps_its_points_up_to_the_stop(self) -> None:
        swept = np.arange(0, 6) * SWEEP_STEP_V
        currents = {"outa": np.full(6, 5e-6), "outb": np.full(6, 1e-5)}
        curve = output_curve(
            swept, currents, [("outa", 1), ("outb", 2)], 5e-6, 0.03, 0.025
        )
        self.assertEqual(len(curve.voltage), 4)
        self.assertEqual(len(curve.outputs["outb"].current), 4)
        # Within the band to the curve's last point, its high end.
        self.assertEqual(value_in(curve.outputs["outb"].high, "V"), float(swept[3]))
        # Without a band, no span.
        bare = output_curve(swept, currents, [("outa", 1)], 5e-6, 0.03, None)
        self.assertFalse(bare.outputs["outa"].HasField("low"))


class OutputComplianceTest(unittest.TestCase):
    def test_its_plan_sweeps_the_held_outputs_source_to_the_stop(self) -> None:
        planned = OutputCompliance().plan(
            _parameters(), Fixture(fixture_view(fixture_proto(_held())))
        )
        self.assertEqual(planned.analyses, (Dc("VOUT", 0.0, 1.8, SWEEP_STEP_V),))
        self.assertEqual(planned.drives, ())

    def test_its_roles_and_its_stop_are_refused_where_they_mean_nothing(self) -> None:
        held = Fixture(fixture_view(fixture_proto(_held())))
        for parameters, error, why in (
            (
                _parameters(stop=Quantity(value=0, unit="V")),
                ValueError,
                "isn't above 0 V",
            ),
            (
                _parameters(band=Quantity(value=0, unit="1")),
                ValueError,
                "positive fraction",
            ),
        ):
            with self.subTest(why=why):
                with self.assertRaisesRegex(error, why):
                    OutputCompliance().plan(parameters, held)
        swept = _parameters()
        swept.swept.name = "VX"
        with self.assertRaisesRegex(RoleError, "no voltage source 'VX'"):
            OutputCompliance().plan(swept, held)

    def _run_program(
        self, parameters: OutputComplianceParameters, testbench: Block
    ) -> tuple[OutputCurve, Figure]:
        """Plans, simulates, extracts and shows `parameters` on `testbench`
        through `output_compliance_program`."""
        (condition,) = nominal.resolve(_PDK)
        fixture = fixture_proto(testbench)
        view = fixture_view(fixture, _PDK.descriptor)
        path = program(_PROGRAM)

        def call(request: protocol_pb2.Request) -> protocol_pb2.Response:
            requests = protocol_pb2.Requests(
                views={"held": view},
                requests=[request],
            )
            responses = run(path, requests)
            if request.WhichOneof("call") in ("plan", "advance"):
                compile_inputs = protocol_pb2.CompileInputs(
                    pdk=_PDK.descriptor,
                    fixtures={"held": fixture},
                    calls=[
                        protocol_pb2.CompileCall(
                            id=request.id,
                            fixture="held",
                            condition=condition_proto(condition),
                        )
                    ],
                )
                responses = compile_responses(compile_inputs, responses)
            (response,) = responses.responses
            return response

        planned = call(
            protocol_pb2.Request(
                id="plan",
                parameters=pack(parameters),
                fixture="held",
                plan=protocol_pb2.Plan(),
            )
        )
        assert planned.WhichOneof("outcome") == "planned", planned
        ngspice, environment = _ngspice()
        results = [
            simulation_result(
                sim.session,
                kernel.execute(
                    sim.request,
                    pdk_lib.models_root(_PDK),
                    ngspice,
                    environment,
                    timeout=60,
                ),
                fixture,
                _PDK.descriptor,
                sim.probes,
            )
            for sim in planned.planned.simulations
        ]
        extracted = call(
            protocol_pb2.Request(
                id="extract",
                parameters=pack(parameters),
                fixture="held",
                extract=protocol_pb2.Extract(results=results),
            )
        )
        assert extracted.WhichOneof("outcome") == "result", extracted
        shown = call(
            protocol_pb2.Request(
                id="show",
                parameters=pack(parameters),
                fixture="held",
                show=protocol_pb2.Show(results=results, result=extracted.result),
            )
        )
        assert shown.WhichOneof("outcome") == "figure", shown
        return unpack(extracted.result, OutputCurve), shown.figure

    def test_show_through_program_matches_extract_with_and_without_band(self) -> None:
        # With band: resistors give linear I = V / R; set reference and weights
        # so outa (R=100k, I_nom=5uA -> V=0.5V) and outb (R=100k, I_nom=10uA -> V=1.0V)
        # cross 1 ± 2.5% cleanly on a 0..1.8 V sweep (outa is outside at 0.9 V,
        # outb is within 2.5% around 1.0 V — wait: at 0.9 V outb is 9uA = 0.9*nom,
        # so pick reference=9uA -> outa crosses at 0.9 V (mid-sweep) and outb
        # is outside at 0.9 V!).
        with_band = _parameters(reference=Quantity(value=9e-6, unit="A"))
        found, shown = self._run_program(with_band, _held())
        self.assertEqual(len(shown.panels), 1)
        (panel,) = shown.panels
        self.assertEqual((panel.x.label, panel.x.unit), ("output voltage", "V"))
        self.assertEqual((panel.y.label, panel.y.unit), ("current / nominal", "A/A"))
        self.assertEqual(
            [(c.name, c.collection, c.key) for c in panel.curves],
            [("outa", "outputs", "outa"), ("outb", "outputs", "outb")],
        )
        for curve, (net, weight) in zip(
            panel.curves, (("outa", 1.0), ("outb", 2.0)), strict=True
        ):
            np.testing.assert_allclose(curve.x, list(found.voltage))
            np.testing.assert_allclose(
                curve.y, np.asarray(found.outputs[net].current) / (weight * 9e-6)
            )
        self.assertEqual(
            [(r.axis, r.value, r.label) for r in panel.references],
            [(Side.Y, 0.975, "1 − 2.5%"), (Side.Y, 1.025, "1 + 2.5%")],
        )
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in shown.fields],
            [("outputs.low", 0, Side.X), ("outputs.high", 0, Side.X)],
        )
        by_field_key = {(m.field, m.key): m for m in panel.markers}
        for net, weight in (("outa", 1.0), ("outb", 2.0)):
            low_m = by_field_key[("outputs.low", net)]
            high_m = by_field_key[("outputs.high", net)]
            self.assertAlmostEqual(
                low_m.x, value_in(found.outputs[net].low, "V"), places=12
            )
            self.assertAlmostEqual(
                high_m.x, value_in(found.outputs[net].high, "V"), places=12
            )
            ratio = np.asarray(found.outputs[net].current) / (weight * 9e-6)
            self.assertAlmostEqual(
                low_m.y, float(np.interp(low_m.x, found.voltage, ratio)), places=12
            )
            self.assertAlmostEqual(
                high_m.y, float(np.interp(high_m.x, found.voltage, ratio)), places=12
            )
        # outa crosses the band at both edges (1 - 0.025 and 1 + 0.025);
        # outb is at 0.5 A/A at half the sweep (outside the band), so both markers
        # sit on the curve at (0.9 V, 0.5 A/A).
        self.assertAlmostEqual(
            by_field_key[("outputs.low", "outa")].y, 0.975, places=12
        )
        self.assertAlmostEqual(
            by_field_key[("outputs.high", "outa")].y, 1.025, places=12
        )
        self.assertAlmostEqual(by_field_key[("outputs.low", "outb")].x, 0.9, places=12)
        self.assertAlmostEqual(by_field_key[("outputs.low", "outb")].y, 0.5, places=9)
        self.assertAlmostEqual(by_field_key[("outputs.high", "outb")].x, 0.9, places=12)
        self.assertAlmostEqual(by_field_key[("outputs.high", "outb")].y, 0.5, places=9)

        # Without band: curves alone, no keys, no references, no markers, no places.
        without_band = _parameters()
        without_band.ClearField("band")
        found_bare, shown_bare = self._run_program(without_band, _held())
        (bare_panel,) = shown_bare.panels
        self.assertEqual([c.name for c in bare_panel.curves], ["outa", "outb"])
        self.assertTrue(all(not c.HasField("key") for c in bare_panel.curves))
        self.assertTrue(all(c.collection == "" for c in bare_panel.curves))
        self.assertEqual(list(bare_panel.markers), [])
        self.assertEqual(list(bare_panel.references), [])
        self.assertEqual(list(shown_bare.fields), [])
        for net, curve in zip(("outa", "outb"), bare_panel.curves, strict=True):
            np.testing.assert_allclose(curve.x, list(found_bare.voltage))

        # Every Quantity field of OutputCurve (including inside OutputSpan) is placed.
        quantities: set[str] = set()
        descriptor = found.DESCRIPTOR
        assert descriptor is not None
        for f in descriptor.fields:
            if f.message_type is None:
                continue
            if f.message_type.GetOptions().map_entry:
                val = f.message_type.fields_by_name["value"]
                assert val.message_type is not None
                for sub in val.message_type.fields:
                    if (
                        sub.message_type is not None
                        and sub.message_type.full_name == "ledare.Quantity"
                    ):
                        quantities.add(f"{f.name}.{sub.name}")
            elif f.message_type.full_name == "ledare.Quantity":
                quantities.add(f.name)
        self.assertEqual(quantities - {f.field for f in shown.fields}, set())

    def test_show_markers_stay_on_curve_when_band_reaches_sweep_ends(self) -> None:
        voltage = np.array([0.0, 0.9, 1.8])
        # outa stays inside ±2.5% across the whole sweep (never leaves at either end);
        # outb is outside at half the sweep (ratio 1.1 at 0.9 V).
        currents = {
            "outa": np.array([4.95e-6, 5.0e-6, 5.05e-6]),
            "outb": np.array([1.0e-5, 1.1e-5, 1.0e-5]),
        }
        result = output_curve(
            voltage, currents, [("outa", 1.0), ("outb", 2.0)], 5e-6, 1.8, 0.025
        )
        shown = OutputCompliance().show(
            _parameters(),
            Fixture(fixture_view(fixture_proto(_held()))),
            Results(sessions=()),
            result,
        )
        figure.check(shown, result, "OutputCompliance")
        by_field_key = {(m.field, m.key): (m.x, m.y) for m in shown.panels[0].markers}
        # outa never leaves the band: markers sit on the curve at 0 V (0.99) and 1.8 V (1.01).
        self.assertAlmostEqual(by_field_key[("outputs.low", "outa")][0], 0.0, places=12)
        self.assertAlmostEqual(
            by_field_key[("outputs.low", "outa")][1], 0.99, places=12
        )
        self.assertAlmostEqual(
            by_field_key[("outputs.high", "outa")][0], 1.8, places=12
        )
        self.assertAlmostEqual(
            by_field_key[("outputs.high", "outa")][1], 1.01, places=12
        )
        # outb is outside the band at half the sweep: both markers sit at (0.9 V, 1.1).
        self.assertAlmostEqual(by_field_key[("outputs.low", "outb")][0], 0.9, places=12)
        self.assertAlmostEqual(by_field_key[("outputs.low", "outb")][1], 1.1, places=12)
        self.assertAlmostEqual(
            by_field_key[("outputs.high", "outb")][0], 0.9, places=12
        )
        self.assertAlmostEqual(
            by_field_key[("outputs.high", "outb")][1], 1.1, places=12
        )

    def test_show_through_program_puts_marker_on_segment_crossing_unity(self) -> None:
        """With voltages [0, 1, 2] V, ratios [0.90, 1.02, 1.03] and a 2.5% band,
        `span` interpolates |ratio - 1| across unity to low = 0.9375 V; the
        drawn segment from (0 V, 0.90) to (1 V, 1.02) is at 1.0125 A/A there
        (not 0.975 A/A), and the marker sits on the segment at the result's low."""
        voltage = np.array([0.0, 1.0, 2.0], dtype="<f8")
        reference = 5e-6
        i_outa = np.array([0.90, 1.02, 1.03], dtype="<f8") * reference
        i_outb = np.array([1.0, 1.0, 1.0], dtype="<f8") * (2.0 * reference)
        sim_result = protocol_pb2.SimulationResult(
            analyses=[
                protocol_pb2.AnalysisResult(
                    sweep=protocol_pb2.Series(real=voltage.tolist()),
                    currents=[
                        protocol_pb2.Named(
                            name="AA", values=protocol_pb2.Series(real=i_outa.tolist())
                        ),
                        protocol_pb2.Named(
                            name="AB", values=protocol_pb2.Series(real=i_outb.tolist())
                        ),
                    ],
                    ground="gnd",
                )
            ]
        )
        parameters = _parameters(stop=Quantity(value=2.0, unit="V"))
        fixture = fixture_proto(_held())
        view = fixture_view(fixture, _PDK.descriptor)
        path = program(_PROGRAM)

        def call(request: protocol_pb2.Request) -> protocol_pb2.Response:
            requests = protocol_pb2.Requests(
                views={"held": view},
                requests=[request],
            )
            responses = run(path, requests)
            (response,) = responses.responses
            return response

        extracted = call(
            protocol_pb2.Request(
                id="extract",
                parameters=pack(parameters),
                fixture="held",
                extract=protocol_pb2.Extract(results=[sim_result]),
            )
        )
        assert extracted.WhichOneof("outcome") == "result", extracted
        found = unpack(extracted.result, OutputCurve)
        shown_resp = call(
            protocol_pb2.Request(
                id="show",
                parameters=pack(parameters),
                fixture="held",
                show=protocol_pb2.Show(results=[sim_result], result=extracted.result),
            )
        )
        assert shown_resp.WhichOneof("outcome") == "figure", shown_resp
        shown = shown_resp.figure
        (panel,) = shown.panels
        low_a = next(
            m for m in panel.markers if m.field == "outputs.low" and m.key == "outa"
        )
        high_a = next(
            m for m in panel.markers if m.field == "outputs.high" and m.key == "outa"
        )
        expected_low = value_in(found.outputs["outa"].low, "V")
        expected_high = value_in(found.outputs["outa"].high, "V")
        self.assertAlmostEqual(expected_low, 0.9375, places=12)
        self.assertAlmostEqual(low_a.x, expected_low, places=12)
        # Segment (0, 0.90) -> (1, 1.02) at x = 0.9375 is 1.0125 A/A, not 0.975.
        self.assertAlmostEqual(low_a.y, 1.0125, places=12)
        self.assertAlmostEqual(
            low_a.y,
            float(np.interp(low_a.x, [0.0, 1.0, 2.0], [0.90, 1.02, 1.03])),
            places=12,
        )
        self.assertAlmostEqual(expected_high, 1.5, places=12)
        self.assertAlmostEqual(high_a.x, expected_high, places=12)
        self.assertAlmostEqual(high_a.y, 1.025, places=12)
        self.assertIn(
            "magnitude interpolated between the sweep's points", shown.caption
        )


if __name__ == "__main__":
    unittest.main()
