# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""OutputStep (output_step.py): its reductions of a step's waveforms, its
plan, the stepped ammeter driven from the held level less each voltage, its
refusals, and its figure run through `output_step_program` on passive
fixtures of its own."""

from __future__ import annotations

import math
import os
import unittest

import numpy as np

from blocks.mirror_bank.measurements import output_step_pb2
from blocks.mirror_bank.measurements.output_step import (
    OutputStep,
    ramp_end,
    step_response,
)
from blocks.mirror_bank.measurements.output_step_pb2 import OutputStepParameters
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.sim import kernel
from ledare.sim.simulator import _ngspice
from ledare.spec.conditions import nominal
from ledare.spec.measurements import analysis, protocol_pb2
from ledare.spec.measurements.figure_pb2 import Curve, Figure, Side
from ledare.spec.measurements.framework.compile_rust import compile_responses
from ledare.spec.measurements.framework.decode import fixture_view, simulation_result
from ledare.spec.measurements.framework.protocol import (
    condition_proto,
    fixture_proto,
)
from ledare.spec.measurements.harness import program, run
from ledare.spec.measurements.measurement_type import Fixture, RoleError, Tran, drive
from ledare.spec.measurements.protocol import (
    pack,
    unpack,
)
from ledare.spec.measurements.roles_pb2 import Net, Source

_PDK = pdk_lib.load("gf180mcuD")
_HELD = 1.65
_PROGRAM = os.environ["MEASUREMENT_PROGRAM_RLOCATION"]


def _times(count: int) -> np.ndarray:
    return np.arange(-1, count - 1, dtype=float) * 1e-9


def _response(
    current: list[float],
    sample_s: tuple[float, ...] = (),
    fractions: tuple[float, ...] = (),
) -> output_step_pb2.OutputStep:
    return step_response(
        "outd",
        _times(len(current)),
        np.array([0.4] + [1.4] * (len(current) - 1)),
        np.array([0.7, 0.69] + [0.7] * (len(current) - 2)),
        {"outa": np.array(current) * 1e-6},
        sample_s,
        fractions,
    )


def _held() -> Block:
    """Two outputs held at `_HELD` by VOUT through their ammeters, AA and
    AD, each loaded by a resistor, and ibias fed by IBIAS into a
    resistor."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("IBIAS", parts.isource(5e-6), p="gnd", n="ibias")
    netlist.add("RBIAS", parts.resistor(1e5), a="ibias", b="gnd")
    netlist.add("VOUT", parts.vsource(_HELD), p="vo", n="gnd")
    for name, net in (("AA", "outa"), ("AD", "outd")):
        netlist.add(name, parts.vsource(0.0), p="vo", n=net)
        netlist.add(f"R{net.upper()}", parts.resistor(1e5), a=net, b="gnd")
    return netlist.build("held", [ground("gnd")])


def _parameters(**changed: object) -> OutputStepParameters:
    parameters = OutputStepParameters(
        ammeters=[Source(name="AA"), Source(name="AD")],
        stepped=Source(name="AD"),
        held=Source(name="VOUT"),
        input=Net(name="ibias"),
        before=Quantity(value=_HELD - 0.5, unit="V"),
        after=Quantity(value=_HELD + 0.5, unit="V"),
        rise=Quantity(value=1e-9, unit="s"),
        observe=Quantity(value=4e-7, unit="s"),
        samples=[Quantity(value=2e-8, unit="s")],
        fractions=[Quantity(value=0.01, unit="1")],
    )
    for name, value in changed.items():
        if isinstance(value, bool):
            setattr(parameters, name, value)
        else:
            field = getattr(parameters, name)
            if isinstance(value, Quantity):
                field.CopyFrom(value)
            else:
                field.name = str(value)
    return parameters


class StepResponseTest(unittest.TestCase):
    def test_signed_error_is_interpolated_from_the_initial_current(self) -> None:
        last = float(np.nextafter(_times(5)[-1], math.inf))
        response = _response([10, 12, 10, 8, 10], sample_s=(5e-10, 1.5e-09, last))
        errors = [value_in(e, "1") for e in response.outputs["outa"].error]
        self.assertAlmostEqual(errors[0], 0.1)
        self.assertAlmostEqual(errors[1], -0.1)
        self.assertAlmostEqual(errors[2], 0.0)
        absolute = [value_in(e, "1") for e in response.outputs["outa"].absolute_error]
        self.assertAlmostEqual(absolute[1], 0.1)
        self.assertAlmostEqual(value_in(response.bias_kick, "V"), 0.01)

    def test_recovery_waits_for_the_last_excursion(self) -> None:
        response = _response([10, 12, 10, 12, 10, 10], fractions=(0.05,))
        (settling,) = response.outputs["outa"].settling
        self.assertAlmostEqual(value_in(settling, "s"), 3e-9)

    def test_a_persistent_change_does_not_settle_to_its_new_current(self) -> None:
        response = _response([10, 12, 11, 11], sample_s=(2e-09,), fractions=(0.05,))
        (settling,) = response.outputs["outa"].settling
        self.assertEqual(value_in(settling, "s"), math.inf)
        (error,) = response.outputs["outa"].error
        self.assertAlmostEqual(value_in(error, "1"), 0.1)

    def test_always_inside_the_band_is_zero_and_zero_current_is_undefined(self) -> None:
        (settling,) = (
            _response([10, 10, 10], fractions=(0.01,)).outputs["outa"].settling
        )
        self.assertEqual(value_in(settling, "s"), 0.0)
        for asked in ({"sample_s": (0.0,)}, {"fractions": (0.01,)}):
            with self.subTest(asked=asked):
                outa = _response([0, 1, 0], **asked).outputs["outa"]
                self.assertEqual(len(outa.error), 0)
                self.assertEqual(len(outa.absolute_error), 0)
                self.assertEqual(len(outa.settling), 0)
                # Its waveform is kept.
                self.assertEqual(len(outa.current), 3)

    def test_a_zero_current_output_leaves_the_others_figures(self) -> None:
        response = step_response(
            "outd",
            _times(3),
            np.array([0.4, 1.4, 1.4]),
            np.array([0.7, 0.69, 0.7]),
            {
                "outa": np.array([10, 11, 10]) * 1e-6,
                "outd": np.array([0, 20, 40]) * 1e-6,
            },
            (0.0,),
            (0.05,),
        )
        (error,) = response.outputs["outa"].error
        self.assertAlmostEqual(value_in(error, "1"), 0.1)
        self.assertEqual(len(response.outputs["outa"].settling), 1)
        outd = response.outputs["outd"]
        self.assertEqual((len(outd.error), len(outd.settling)), (0, 0))

    def test_invalid_times_and_bands_are_refused(self) -> None:
        for after in (-1e-9, 2e-9, math.nan, math.inf):
            with self.subTest(after=after):
                with self.assertRaisesRegex(ValueError, "observation window"):
                    _response([10, 11, 10], sample_s=(after,))
        for fraction in (0.0, -0.01, math.nan, math.inf):
            with self.subTest(fraction=fraction):
                with self.assertRaisesRegex(ValueError, "finite and positive"):
                    _response([10, 11, 10], fractions=(fraction,))


class OutputStepTest(unittest.TestCase):
    def test_its_plan_drives_the_stepped_ammeter_about_the_held_level(self) -> None:
        """A hold of twenty ramps at the voltage before, the ramp to the
        voltage after, each the held level less its ammeter's drive, and
        a step of at most a tenth of the ramp or a thousandth of the
        window."""
        held = Fixture(fixture_view(fixture_proto(_held())))
        planned = OutputStep().plan(_parameters(), held)
        end = ramp_end(1e-9)
        self.assertEqual(end, 21e-9)
        maximum = min(1e-9 / 10, 4e-7 / 1000)
        self.assertEqual(
            planned.analyses,
            (Tran(min(1e-9 / 50, maximum), end + 4e-7, maximum, method="gear"),),
        )
        before = _HELD - (_HELD - 0.5)
        after = _HELD - (_HELD + 0.5)
        self.assertEqual(
            planned.drives,
            (
                drive(
                    "AD",
                    before,
                    transient=[(0.0, before), (20e-9, before), (end, after)],
                ),
            ),
        )
        # A longest step of its own, where it is less, and trapezoidal
        # integration where asked.
        fine = OutputStep().plan(
            _parameters(max_step=Quantity(value=50e-12, unit="s"), trapezoidal=True),
            held,
        )
        self.assertEqual(
            fine.analyses,
            (Tran(min(1e-9 / 50, 50e-12), end + 4e-7, 50e-12, method="trapezoidal"),),
        )

    def test_its_roles_and_times_are_refused_where_they_mean_nothing(self) -> None:
        held = Fixture(fixture_view(fixture_proto(_held())))
        for changed, error, why in (
            ({"stepped": "VOUT"}, RoleError, "VOUT is none of the outputs' ammeters"),
            ({"held": "VX"}, RoleError, "no voltage source 'VX'"),
            (
                {"before": Quantity(value=math.nan, unit="V")},
                ValueError,
                "output voltages must be finite",
            ),
            (
                {"rise": Quantity(value=0.0, unit="s")},
                ValueError,
                "finite and positive",
            ),
            (
                {"max_step": Quantity(value=-1e-12, unit="s")},
                ValueError,
                "max_step_s must be finite and positive",
            ),
        ):
            with self.subTest(why=why):
                with self.assertRaisesRegex(error, why):
                    OutputStep().plan(_parameters(**changed), held)


def _coupled(
    *,
    dc_leak_ohm: float | None = None,
    zero_outa: bool = False,
    held_v: float = _HELD,
) -> Block:
    """Three outputs held at `held_v` through ammeters AA, AB and AD, with RC
    coupling from the stepped output `outd` into `outa`, `outb` and `ibias`."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("IBIAS", parts.isource(5e-6), p="gnd", n="ibias")
    netlist.add("RBIAS", parts.resistor(1e5), a="ibias", b="gnd")
    netlist.add("CBI", parts.capacitor(200e-15), a="ibias", b="gnd")
    netlist.add("CDI", parts.capacitor(20e-15), a="outd", b="ibias")
    netlist.add("VOUT", parts.vsource(held_v), p="vo", n="gnd")
    for name, net in (("AA", "outa"), ("AB", "outb"), ("AD", "outd")):
        netlist.add(name, parts.vsource(0.0), p="vo", n=net)
        netlist.add(f"R{net.upper()}", parts.resistor(1e5), a=net, b="gnd")
        if zero_outa and net != "outa":
            # With `held_v = 0.0`, `outa` sits at 0 V with 0 A DC current while
            # `outb` and `outd` sink a steady bias current.
            netlist.add(f"I{net.upper()}", parts.isource(16.5e-6), p=net, n="gnd")
    # Fast capacitive feedthrough during the 1 ns ramp plus distinct RC
    # recovery tails into outa and outb.
    netlist.add("CSPIKE", parts.capacitor(50e-15), a="outd", b="outa")
    netlist.add("RCA", parts.resistor(1e6), a="outd", b="ma")
    netlist.add("CCA", parts.capacitor(30e-15), a="ma", b="outa")
    netlist.add("RCB", parts.resistor(1e6), a="outd", b="mb")
    netlist.add("CCB", parts.capacitor(50e-15), a="mb", b="outb")
    if dc_leak_ohm is not None:
        netlist.add("RLEAK", parts.resistor(dc_leak_ohm), a="outd", b="outa")
    return netlist.build("coupled", [ground("gnd")])


def _coupled_parameters(
    *,
    held_v: float = _HELD,
    before_v: float | None = None,
    after_v: float | None = None,
    samples: tuple[float, ...] = (20e-9,),
    fractions: tuple[float, ...] = (0.01, 0.002),
    observe_s: float = 4e-7,
) -> OutputStepParameters:
    return OutputStepParameters(
        ammeters=[Source(name="AA"), Source(name="AB"), Source(name="AD")],
        stepped=Source(name="AD"),
        held=Source(name="VOUT"),
        input=Net(name="ibias"),
        before=Quantity(value=held_v - 0.5 if before_v is None else before_v, unit="V"),
        after=Quantity(value=held_v + 0.5 if after_v is None else after_v, unit="V"),
        rise=Quantity(value=1e-9, unit="s"),
        observe=Quantity(value=observe_s, unit="s"),
        samples=[Quantity(value=s, unit="s") for s in samples],
        fractions=[Quantity(value=f, unit="1") for f in fractions],
    )


def _curve_y_at(curve: Curve, target_x: float) -> float:
    """Linearly interpolated y on `curve` at `target_x`; raises AssertionError
    if any sample is non-finite or `target_x` lies outside the curve's x
    span."""
    xs = np.asarray(curve.x, dtype=np.float64)
    ys = np.asarray(curve.y, dtype=np.float64)
    if len(xs) == 0 or not (np.all(np.isfinite(xs)) and np.all(np.isfinite(ys))):
        raise AssertionError(f"curve {curve.name!r} has non-finite or empty samples")
    if xs[0] - 1e-18 <= target_x <= xs[-1] + 1e-18:
        return float(np.interp(target_x, xs, ys))
    raise AssertionError(f"curve {curve.name!r} does not cover {target_x}")


def _assert_magnitude_curve_matches(
    test: unittest.TestCase,
    curve: Curve,
    ext_t: np.ndarray,
    ext_signed: np.ndarray,
    *,
    atol: float,
    require_crossing: bool = False,
) -> None:
    """Checks a magnitude curve against `|interp(ext_t, ext_signed)|` at every
    vertex, at every segment midpoint, and at every zero crossing of the signed
    waveform so opposite-sign segments cannot bridge across zero."""
    cx = np.asarray(curve.x, dtype=np.float64)
    cy = np.asarray(curve.y, dtype=np.float64)
    test.assertTrue(np.all(np.isfinite(cx)))
    test.assertTrue(np.all(np.isfinite(cy)))
    test.assertTrue(np.all(np.diff(cx) > 0))
    crossings = [
        z for z in analysis.crossings(ext_t, ext_signed, 0.0) if cx[0] < z < cx[-1]
    ]
    if require_crossing:
        # Require at least one strict sign change between simulator samples so
        # the test fails without interpolated zero-crossing vertices.
        strict = [
            i
            for i in range(len(ext_signed) - 1)
            if ext_signed[i] * ext_signed[i + 1] < 0
            and cx[0] < ext_t[i]
            and ext_t[i + 1] < cx[-1]
        ]
        test.assertTrue(strict, f"fixture for {curve.name!r} never changed sign")
        test.assertTrue(crossings)
    midpoints = 0.5 * (cx[:-1] + cx[1:])
    probes = np.concatenate((cx, midpoints, np.asarray(crossings, dtype=np.float64)))
    np.testing.assert_allclose(
        np.interp(probes, cx, cy),
        np.abs(np.interp(probes, ext_t, ext_signed)),
        atol=atol,
    )
    for z in crossings:
        test.assertAlmostEqual(_curve_y_at(curve, z), 0.0, delta=atol)


def _run_program(
    parameters: OutputStepParameters, testbench: Block
) -> tuple[output_step_pb2.OutputStep, Figure]:
    """Plans, simulates, extracts and shows `parameters` on `testbench`
    through `output_step_program`."""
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
    return unpack(extracted.result, output_step_pb2.OutputStep), shown.figure


def _assert_placed_markers_in_open(test: unittest.TestCase, fig: Figure) -> None:
    """Checks that every marker of a field placed on a panel lies inside that
    panel's opening ranges (shared or per-panel x, and y) when set."""
    placed = {(f.panel, f.field) for f in fig.fields}
    shared_ox = fig.open_x if fig.HasField("open_x") else None
    for panel_index, panel in enumerate(fig.panels):
        ox = (
            shared_ox
            if fig.shared_x
            else (panel.open_x if panel.HasField("open_x") else None)
        )
        oy = panel.open_y if panel.HasField("open_y") else None
        for m in panel.markers:
            if not m.field or (panel_index, m.field) not in placed:
                continue
            if ox is not None:
                test.assertGreaterEqual(m.x, ox.low)
                test.assertLessEqual(m.x, ox.high)
            if oy is not None:
                test.assertGreaterEqual(m.y, oy.low)
                test.assertLessEqual(m.y, oy.high)


class OutputStepShowTest(unittest.TestCase):
    def test_show_through_program_matches_extract_and_lists_gaps(self) -> None:
        found, shown = _run_program(_coupled_parameters(), _coupled())
        self.assertTrue(shown.shared_x)
        self.assertEqual(len(shown.panels), 4)
        p_v, p_other, p_step, p_bias = shown.panels
        self.assertEqual(
            [(p.x.label, p.x.unit, p.y.label, p.y.unit) for p in shown.panels],
            [
                ("time from ramp end", "s", "stepped voltage (outd)", "V"),
                ("time from ramp end", "s", "other outputs, |current error|", "%"),
                (
                    "time from ramp end",
                    "s",
                    "stepped output (outd), current error",
                    "%",
                ),
                ("time from ramp end", "s", "reference input departure", "V"),
            ],
        )
        # Full transient is kept on the shared time axis across every panel.
        self.assertFalse(shown.HasField("open_x"))
        for panel in shown.panels:
            self.assertFalse(panel.HasField("open_x"))
            for curve in panel.curves:
                self.assertAlmostEqual(curve.x[0], found.time[0], places=15)
                self.assertAlmostEqual(curve.x[-1], found.time[-1], places=15)
        self.assertFalse(p_v.HasField("open_y"))
        self.assertFalse(p_step.HasField("open_y"))
        self.assertFalse(p_bias.HasField("open_y"))
        expected_scale = max(1.0, 0.2, *(m.y for m in p_other.markers))
        self.assertTrue(p_other.HasField("open_y"))
        self.assertEqual(p_other.open_y.low, 0.0)
        self.assertAlmostEqual(p_other.open_y.high, 2.5 * expected_scale, places=12)
        self.assertLess(p_other.open_y.high, max(max(c.y) for c in p_other.curves))
        _assert_placed_markers_in_open(self, shown)
        # Other outputs panel is keyed by output net.
        self.assertEqual(
            [(c.name, c.collection, c.key) for c in p_other.curves],
            [("outa", "outputs", "outa"), ("outb", "outputs", "outb")],
        )
        # Stepped output panel is unkeyed and matches outd's signed current error.
        self.assertEqual(
            [(c.name, c.collection, c.HasField("key")) for c in p_step.curves],
            [("outd", "", False)],
        )
        # Every curve is uncropped and agrees with what `extract` read, at
        # vertices, segment midpoints and zero crossings.
        ext_t = np.asarray(found.time, dtype=np.float64)
        ext_v = np.asarray(found.voltage, dtype=np.float64)
        ext_b_signed = (
            np.asarray(found.bias_voltage, dtype=np.float64) - found.bias_voltage[0]
        )
        raw_d = np.asarray(found.outputs["outd"].current, dtype=np.float64)
        ext_step_pct = (raw_d / raw_d[0] - 1.0) * 100.0
        np.testing.assert_allclose(
            p_v.curves[0].y, np.interp(p_v.curves[0].x, ext_t, ext_v), atol=1e-12
        )
        np.testing.assert_allclose(
            p_step.curves[0].y,
            np.interp(p_step.curves[0].x, ext_t, ext_step_pct),
            atol=1e-9,
        )
        self.assertGreater(float(np.max(np.abs(p_step.curves[0].y))), 1.0)
        _assert_magnitude_curve_matches(
            self, p_bias.curves[0], ext_t, ext_b_signed, atol=1e-12
        )
        for net, curve in zip(("outa", "outb"), p_other.curves, strict=True):
            raw = np.asarray(found.outputs[net].current, dtype=np.float64)
            err_pct = (raw / raw[0] - 1.0) * 100.0
            _assert_magnitude_curve_matches(self, curve, ext_t, err_pct, atol=1e-9)
        self.assertNotIn("crop", shown.caption.lower())
        self.assertNotIn("zoom", shown.caption.lower())

        # Indexed places cover every sample's absolute_error, every fraction's
        # settling, and bias_kick.
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in shown.fields],
            [
                ("outputs.absolute_error[0]", 1, Side.Y),
                ("outputs.settling[0]", 1, Side.X),
                ("outputs.settling[1]", 1, Side.X),
                ("bias_kick", 3, Side.Y),
            ],
        )

        # Keyed markers on panel 1: one per other output for the sample and
        # each finite settling band; each agrees with `extract` and lies on
        # its own curve.
        curves_by_net = {c.name: c for c in p_other.curves}
        by_field_key = {(m.field, m.key): m for m in p_other.markers}
        self.assertEqual(len(by_field_key), 6)
        for net in ("outa", "outb"):
            sample_m = by_field_key[("outputs.absolute_error[0]", net)]
            self.assertEqual(sample_m.label, net)
            self.assertAlmostEqual(sample_m.x, 20e-9, places=15)
            self.assertAlmostEqual(
                sample_m.y,
                value_in(found.outputs[net].absolute_error[0], "%"),
                places=9,
            )
            self.assertAlmostEqual(
                sample_m.y, _curve_y_at(curves_by_net[net], sample_m.x), places=9
            )
            for idx, pct in enumerate(("1%", "0.2%")):
                settle_m = by_field_key[(f"outputs.settling[{idx}]", net)]
                self.assertEqual(settle_m.label, f"{net} {pct}")
                expected_t = value_in(found.outputs[net].settling[idx], "s")
                self.assertTrue(math.isfinite(expected_t) and expected_t > 0.0)
                self.assertAlmostEqual(settle_m.x, expected_t, places=15)
                self.assertAlmostEqual(
                    settle_m.y, _curve_y_at(curves_by_net[net], settle_m.x), places=9
                )

        # Reference lines: settling bands ascending (so the lowest band claims
        # the right-side space first), plus unlabelled vertical sample marker.
        self.assertEqual(
            [(r.axis, r.value, r.label) for r in p_other.references],
            [
                (Side.Y, 0.2, "0.2%"),
                (Side.Y, 1.0, "1%"),
                (Side.X, 20e-9, ""),
            ],
        )

        # Bias kick marker lies on the bias departure curve.
        (kick_m,) = p_bias.markers
        self.assertEqual(kick_m.field, "bias_kick")
        self.assertAlmostEqual(kick_m.y, value_in(found.bias_kick, "V"), places=12)
        self.assertGreater(kick_m.y, 0.0)
        self.assertAlmostEqual(
            kick_m.y, _curve_y_at(p_bias.curves[0], kick_m.x), places=12
        )

        # Every Quantity field of OutputStep (including inside OutputResponse)
        # is placed (possibly with constant indices) or listed here with why.
        unplaced = {
            "outputs.error": (
                "signed fractional current error; panel 1 draws magnitude "
                "|current error| so outputs.absolute_error[i] lies on a "
                "non-negative y axis and its upper limit holds for both step "
                "directions"
            ),
        }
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
        placed_bases = {f.field.split("[", 1)[0] for f in shown.fields}
        self.assertEqual(quantities - placed_bases, set(unplaced))

    def test_show_handles_no_samples_and_no_fractions(self) -> None:
        _, shown = _run_program(
            _coupled_parameters(samples=(), fractions=()), _coupled()
        )
        p_other = shown.panels[1]
        self.assertEqual(list(p_other.markers), [])
        self.assertEqual(list(p_other.references), [])
        self.assertFalse(p_other.HasField("open_y"))
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in shown.fields],
            [("bias_kick", 3, Side.Y)],
        )
        self.assertTrue(all(np.all(np.isfinite(c.y)) for c in p_other.curves))

        # No bands, with samples: opens y on 0 to 2.5 times the largest sample
        # error and contains every sample marker.
        found_no_bands, shown_no_bands = _run_program(
            _coupled_parameters(samples=(20e-9,), fractions=()), _coupled()
        )
        p_nb = shown_no_bands.panels[1]
        max_sample = max(
            value_in(found_no_bands.outputs[net].absolute_error[0], "%")
            for net in ("outa", "outb")
        )
        self.assertGreater(max_sample, 0.0)
        self.assertTrue(p_nb.HasField("open_y"))
        self.assertEqual(p_nb.open_y.low, 0.0)
        self.assertAlmostEqual(p_nb.open_y.high, 2.5 * max_sample, places=12)
        _assert_placed_markers_in_open(self, shown_no_bands)

        # No samples, with bands: opens y on 0 to 2.5 times the largest band
        # and contains every settling marker.
        _, shown_no_samples = _run_program(
            _coupled_parameters(samples=(), fractions=(0.01, 0.002)), _coupled()
        )
        p_ns = shown_no_samples.panels[1]
        self.assertTrue(p_ns.HasField("open_y"))
        self.assertEqual(p_ns.open_y.low, 0.0)
        self.assertAlmostEqual(p_ns.open_y.high, 2.5 * 1.0, places=12)
        _assert_placed_markers_in_open(self, shown_no_samples)

        # Sample error larger than every band: opens y on 0 to 2.5 times the
        # sample error so its marker lies inside.
        found_large, shown_large = _run_program(
            _coupled_parameters(samples=(2e-9,), fractions=(0.01, 0.002)), _coupled()
        )
        p_lg = shown_large.panels[1]
        large_err = max(
            value_in(found_large.outputs[net].absolute_error[0], "%")
            for net in ("outa", "outb")
        )
        self.assertGreater(large_err, 1.0)
        self.assertTrue(p_lg.HasField("open_y"))
        self.assertEqual(p_lg.open_y.low, 0.0)
        self.assertAlmostEqual(p_lg.open_y.high, 2.5 * large_err, places=12)
        _assert_placed_markers_in_open(self, shown_large)

    def test_show_handles_zero_settling_and_zero_kick(self) -> None:
        # Pure resistive `_held()` has no coupling to outa or ibias: outa stays
        # inside the band from t = 0 (settling = 0) and bias_kick = 0.
        found, shown = _run_program(_parameters(), _held())
        self.assertEqual(value_in(found.outputs["outa"].settling[0], "s"), 0.0)
        self.assertEqual(value_in(found.bias_kick, "V"), 0.0)
        p_other, p_bias = shown.panels[1], shown.panels[3]
        self.assertTrue(p_other.HasField("open_y"))
        self.assertEqual(p_other.open_y.low, 0.0)
        self.assertAlmostEqual(p_other.open_y.high, 2.5, places=12)
        _assert_placed_markers_in_open(self, shown)
        settling_m = next(
            m
            for m in p_other.markers
            if m.field == "outputs.settling[0]" and m.key == "outa"
        )
        self.assertEqual(settling_m.x, 0.0)
        self.assertAlmostEqual(
            settling_m.y, _curve_y_at(p_other.curves[0], 0.0), places=12
        )
        (kick_m,) = p_bias.markers
        self.assertEqual((kick_m.x, kick_m.y), (0.0, 0.0))
        self.assertAlmostEqual(
            kick_m.y, _curve_y_at(p_bias.curves[0], kick_m.x), places=12
        )

        # Even when a large ramp spike occurs before t = 0 and the error is
        # already inside the band by t = 0 (settling = 0), the uncropped curve
        # still contains the settling marker at t = 0.
        found_c, shown_c = _run_program(
            _coupled_parameters(fractions=(5.0,)), _coupled()
        )
        self.assertEqual(value_in(found_c.outputs["outa"].settling[0], "s"), 0.0)
        self.assertTrue(shown_c.panels[1].HasField("open_y"))
        _assert_placed_markers_in_open(self, shown_c)
        settle_a = next(
            m
            for m in shown_c.panels[1].markers
            if m.field == "outputs.settling[0]" and m.key == "outa"
        )
        self.assertEqual(settle_a.x, 0.0)
        self.assertAlmostEqual(
            settle_a.y, _curve_y_at(shown_c.panels[1].curves[0], 0.0), places=9
        )

    def test_show_handles_infinite_settling(self) -> None:
        # Persistent DC leak from outd to outa keeps outa outside 1% past the
        # observation window. `figure.check` requires a placed indexed path to
        # be held by at least one member and every present element to be a set
        # quantity (infinity is a valid set quantity); omitting the marker lets
        # a failing unsettled condition still draw its settling limit.
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("IBIAS", parts.isource(5e-6), p="gnd", n="ibias")
        netlist.add("RBIAS", parts.resistor(1e5), a="ibias", b="gnd")
        netlist.add("VOUT", parts.vsource(_HELD), p="vo", n="gnd")
        for name, net in (("AA", "outa"), ("AD", "outd")):
            netlist.add(name, parts.vsource(0.0), p="vo", n=net)
            netlist.add(f"R{net.upper()}", parts.resistor(1e5), a=net, b="gnd")
        netlist.add("RLEAK", parts.resistor(5e5), a="outd", b="outa")
        leaky = netlist.build("leaky", [ground("gnd")])
        found, shown = _run_program(_parameters(), leaky)
        self.assertEqual(value_in(found.outputs["outa"].settling[0], "s"), math.inf)
        p_v, p_other = shown.panels[0], shown.panels[1]
        self.assertIn(
            ("outputs.settling[0]", 1, Side.X),
            [(f.field, f.panel, f.axis) for f in shown.fields],
        )
        # Only the sample marker is drawn; no settling marker for the unsettled
        # band, and time extends to the end of the observation window.
        self.assertEqual(
            [(m.field, m.key) for m in p_other.markers],
            [("outputs.absolute_error[0]", "outa")],
        )
        expected_hi = 2.5 * max(
            1.0, value_in(found.outputs["outa"].absolute_error[0], "%")
        )
        self.assertTrue(p_other.HasField("open_y"))
        self.assertEqual(p_other.open_y.low, 0.0)
        self.assertAlmostEqual(p_other.open_y.high, expected_hi, places=12)
        _assert_placed_markers_in_open(self, shown)
        self.assertAlmostEqual(p_v.curves[0].x[-1], found.time[-1], places=12)
        self.assertIn("stayed within 1%", shown.caption)

        # Unsettled with no samples: opens y on 0 to 2.5 times the band and
        # still intersects the curve (which starts at 0% before the ramp).
        params_no_samp = _parameters()
        del params_no_samp.samples[:]
        _, shown_ns = _run_program(params_no_samp, leaky)
        self.assertEqual(list(shown_ns.panels[1].markers), [])
        self.assertTrue(shown_ns.panels[1].HasField("open_y"))
        self.assertEqual(shown_ns.panels[1].open_y.low, 0.0)
        self.assertAlmostEqual(shown_ns.panels[1].open_y.high, 2.5, places=12)

    def test_show_omits_outputs_with_zero_initial_current(self) -> None:
        # Case 1: outa starts at exact 0 A while outb and outd carry DC current.
        # `figure.check` skips outa's absent indexed elements while holding
        # outb's and outd's present elements to their values.
        found_one, shown_one = _run_program(
            _coupled_parameters(held_v=0.0, before_v=0.0, after_v=1.0),
            _coupled(zero_outa=True, held_v=0.0),
        )
        self.assertEqual(found_one.outputs["outa"].current[0], 0.0)
        self.assertEqual(len(found_one.outputs["outa"].error), 0)
        self.assertEqual(len(found_one.outputs["outa"].settling), 0)
        self.assertEqual([c.name for c in shown_one.panels[1].curves], ["outb"])
        self.assertEqual(
            {(m.field, m.key) for m in shown_one.panels[1].markers},
            {
                ("outputs.absolute_error[0]", "outb"),
                ("outputs.settling[0]", "outb"),
                ("outputs.settling[1]", "outb"),
            },
        )
        self.assertIn(
            ("outputs.absolute_error[0]", 1, Side.Y),
            [(f.field, f.panel, f.axis) for f in shown_one.fields],
        )
        self.assertIn("omitted for outa", shown_one.caption)

        # Case 2: held at 0 V and stepped from 0 V to 1 V -> every output starts
        # at 0 A, so only stepped voltage and bias departure panels are drawn
        # and no indexed `outputs.*` path is placed (none exists in any member).
        found_all, shown_all = _run_program(
            _coupled_parameters(held_v=0.0, before_v=0.0, after_v=1.0),
            _coupled(held_v=0.0),
        )
        for net in ("outa", "outb", "outd"):
            self.assertEqual(found_all.outputs[net].current[0], 0.0)
            self.assertEqual(len(found_all.outputs[net].error), 0)
        self.assertEqual(len(shown_all.panels), 2)
        self.assertEqual(
            [p.y.label for p in shown_all.panels],
            ["stepped voltage (outd)", "reference input departure"],
        )
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in shown_all.fields],
            [("bias_kick", 1, Side.Y)],
        )
        self.assertIn("omitted for outa, outb, outd", shown_all.caption)

        # Case 3: only the stepped output has nonzero initial current -> its
        # panel takes the |current error| role with keyed curve, places and
        # markers for outd.
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("IBIAS", parts.isource(5e-6), p="gnd", n="ibias")
        netlist.add("RBIAS", parts.resistor(1e5), a="ibias", b="gnd")
        netlist.add("VOUT", parts.vsource(0.0), p="vo", n="gnd")
        netlist.add("AA", parts.vsource(0.0), p="vo", n="outa")
        netlist.add("ROUTA", parts.resistor(1e5), a="outa", b="gnd")
        netlist.add("AD", parts.vsource(0.0), p="vo", n="outd")
        netlist.add("ROUTD", parts.resistor(1e5), a="outd", b="gnd")
        netlist.add("IOUTD", parts.isource(16.5e-6), p="outd", n="gnd")
        only_stepped = netlist.build("only_stepped", [ground("gnd")])
        params_only = OutputStepParameters(
            ammeters=[Source(name="AA"), Source(name="AD")],
            stepped=Source(name="AD"),
            held=Source(name="VOUT"),
            input=Net(name="ibias"),
            before=Quantity(value=0.0, unit="V"),
            after=Quantity(value=1.0, unit="V"),
            rise=Quantity(value=1e-9, unit="s"),
            observe=Quantity(value=4e-7, unit="s"),
            samples=[Quantity(value=2e-8, unit="s")],
            fractions=[Quantity(value=0.01, unit="1")],
        )
        found_step, shown_step = _run_program(params_only, only_stepped)
        self.assertEqual(found_step.outputs["outa"].current[0], 0.0)
        self.assertEqual(len(shown_step.panels), 3)
        p_step = shown_step.panels[1]
        self.assertEqual(p_step.y.label, "stepped output (outd), |current error|")
        self.assertEqual(
            [(c.name, c.collection, c.key) for c in p_step.curves],
            [("outd", "outputs", "outd")],
        )
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in shown_step.fields],
            [
                ("outputs.absolute_error[0]", 1, Side.Y),
                ("outputs.settling[0]", 1, Side.X),
                ("bias_kick", 2, Side.Y),
            ],
        )
        sample_d = next(
            m for m in p_step.markers if m.field == "outputs.absolute_error[0]"
        )
        self.assertEqual(sample_d.key, "outd")
        self.assertAlmostEqual(
            sample_d.y,
            value_in(found_step.outputs["outd"].absolute_error[0], "%"),
            places=9,
        )
        self.assertAlmostEqual(
            sample_d.y, _curve_y_at(p_step.curves[0], sample_d.x), places=9
        )
        expected_step_scale = max(1.0, *(m.y for m in p_step.markers))
        self.assertTrue(p_step.HasField("open_y"))
        self.assertEqual(p_step.open_y.low, 0.0)
        self.assertAlmostEqual(p_step.open_y.high, 2.5 * expected_step_scale, places=12)
        _assert_placed_markers_in_open(self, shown_step)

    def test_show_inserts_zero_crossings_on_all_magnitude_curves(self) -> None:
        # Build a bipolar fixture where outa's error and ibias's departure
        # reverse sign after the ramp via fast direct coupling and a slower
        # inverted path.
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("IBIAS", parts.isource(5e-6), p="gnd", n="ibias")
        netlist.add("RBIAS", parts.resistor(1e5), a="ibias", b="gnd")
        netlist.add("CBI", parts.capacitor(200e-15), a="ibias", b="gnd")
        netlist.add("VOUT", parts.vsource(_HELD), p="vo", n="gnd")
        for name, net in (("AA", "outa"), ("AD", "outd")):
            netlist.add(name, parts.vsource(0.0), p="vo", n=net)
            netlist.add(f"R{net.upper()}", parts.resistor(1e5), a=net, b="gnd")
        netlist.add("EINV", parts.vcvs(-2.0), p="inv", n="gnd", cp="outd", cn="gnd")
        # Fast capacitive pulse (negative current error) + slower DC leak
        # (positive current error) forces outa across 0% error.
        netlist.add("CFAST", parts.capacitor(80e-15), a="outd", b="outa")
        netlist.add("RSLOW", parts.resistor(2e5), a="outd", b="outa")
        # Fast positive kick + delayed inverted kick forces ibias across 0 V.
        netlist.add("CDI", parts.capacitor(20e-15), a="outd", b="ibias")
        netlist.add("RDLY", parts.resistor(1e5), a="inv", b="dly")
        netlist.add("CDLY", parts.capacitor(80e-15), a="dly", b="ibias")
        bipolar = netlist.build("bipolar", [ground("gnd")])
        found, shown = _run_program(
            _parameters(observe=Quantity(value=1e-7, unit="s")), bipolar
        )
        ext_t = np.asarray(found.time, dtype=np.float64)
        raw_a = np.asarray(found.outputs["outa"].current, dtype=np.float64)
        err_a = (raw_a / raw_a[0] - 1.0) * 100.0
        bias_signed = (
            np.asarray(found.bias_voltage, dtype=np.float64) - found.bias_voltage[0]
        )
        _assert_magnitude_curve_matches(
            self,
            shown.panels[1].curves[0],
            ext_t,
            err_a,
            atol=1e-9,
            require_crossing=True,
        )
        _assert_magnitude_curve_matches(
            self,
            shown.panels[3].curves[0],
            ext_t,
            bias_signed,
            atol=1e-12,
            require_crossing=True,
        )

        # Stepped-only fixture (outa starts at 0 A) whose stepped output
        # reverses sign between capacitive ramp feedthrough and final DC shift.
        netlist2 = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist2.add("IBIAS", parts.isource(5e-6), p="gnd", n="ibias")
        netlist2.add("RBIAS", parts.resistor(1e5), a="ibias", b="gnd")
        netlist2.add("VOUT", parts.vsource(0.0), p="vo", n="gnd")
        netlist2.add("AA", parts.vsource(0.0), p="vo", n="outa")
        netlist2.add("ROUTA", parts.resistor(1e5), a="outa", b="gnd")
        netlist2.add("AD", parts.vsource(0.0), p="vo", n="outd")
        netlist2.add("ROUTD", parts.resistor(1e5), a="outd", b="gnd")
        netlist2.add("IOUTD", parts.isource(16.5e-6), p="outd", n="gnd")
        netlist2.add("EBOOST", parts.vcvs(4.0), p="boost", n="gnd", cp="outd", cn="gnd")
        netlist2.add("CDBOOST", parts.capacitor(50e-15), a="boost", b="outd")
        stepped_only = netlist2.build("stepped_bipolar", [ground("gnd")])
        params_only = OutputStepParameters(
            ammeters=[Source(name="AA"), Source(name="AD")],
            stepped=Source(name="AD"),
            held=Source(name="VOUT"),
            input=Net(name="ibias"),
            before=Quantity(value=0.0, unit="V"),
            after=Quantity(value=1.0, unit="V"),
            rise=Quantity(value=1e-9, unit="s"),
            observe=Quantity(value=1e-7, unit="s"),
            samples=[Quantity(value=2e-8, unit="s")],
            fractions=[Quantity(value=0.01, unit="1")],
        )
        found_s, shown_s = _run_program(params_only, stepped_only)
        ext_ts = np.asarray(found_s.time, dtype=np.float64)
        raw_d = np.asarray(found_s.outputs["outd"].current, dtype=np.float64)
        err_d = (raw_d / raw_d[0] - 1.0) * 100.0
        _assert_magnitude_curve_matches(
            self,
            shown_s.panels[1].curves[0],
            ext_ts,
            err_d,
            atol=1e-9,
            require_crossing=True,
        )

    def test_show_emits_sample_reference_at_window_end_and_matches_caption(
        self,
    ) -> None:
        # Sample right at the observation window's end (400 ns) still emits its
        # dashed vertical reference so the caption stays true.
        found, shown = _run_program(
            _coupled_parameters(samples=(4e-7,), observe_s=4e-7), _coupled()
        )
        p_other = shown.panels[1]
        x_refs = [r.value for r in p_other.references if r.axis == Side.X]
        self.assertEqual(len(x_refs), 1)
        self.assertAlmostEqual(x_refs[0], 4e-7, places=15)
        self.assertIn(
            "dashed vertical line marks the sample time", shown.caption.lower()
        )
        for net in ("outa", "outb"):
            sample_m = next(
                m
                for m in p_other.markers
                if m.field == "outputs.absolute_error[0]" and m.key == net
            )
            self.assertAlmostEqual(
                sample_m.y,
                value_in(found.outputs[net].absolute_error[0], "%"),
                places=9,
            )
            curve = next(c for c in p_other.curves if c.name == net)
            self.assertAlmostEqual(sample_m.y, _curve_y_at(curve, sample_m.x), places=9)

        # With no samples, neither a vertical reference nor a sample-line note
        # appears.
        _, no_samples = _run_program(_coupled_parameters(samples=()), _coupled())
        self.assertEqual(
            [r for r in no_samples.panels[1].references if r.axis == Side.X], []
        )
        self.assertNotIn("dashed", no_samples.caption.lower())


if __name__ == "__main__":
    unittest.main()
