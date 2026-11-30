# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""CodeTransition (code_transition.py): its arithmetic, an update's error,
residual charge and settling against the final code's own current, its
plan, and its figure run through `code_transition_program` on passive
fixtures of its own."""

from __future__ import annotations

import math
import os
import unittest

import numpy as np

from blocks.current_dac.measurements.code_transfer import levels
from blocks.current_dac.measurements.code_transition import (
    MAX_STEP_S,
    CodeTransition,
    code_transition,
    edges,
)
from blocks.current_dac.measurements.code_transition_pb2 import (
    CodeTransition as Transition,
)
from blocks.current_dac.measurements.code_transition_pb2 import (
    CodeTransitionParameters,
)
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
from ledare.spec.measurements.measurement_type import Fixture, Op, Results, Tran
from ledare.spec.measurements.protocol import (
    pack,
    results_of,
    unpack,
)
from ledare.spec.measurements.roles_pb2 import Net, Source

_REFERENCE_A = 5e-6
# The nominal condition, which a plan is given and reads nothing of.
(_CONDITION,) = nominal.resolve(pdk_lib.load("gf180mcuD"))
_PDK = pdk_lib.load("gf180mcuD")
_SUPPLY_V = 3.3
_CONTROLS = ("VA", "VAN", "VB", "VBN", "VC", "VCN")
_PROGRAM = os.environ["MEASUREMENT_PROGRAM_RLOCATION"]


def _transition(
    errors_lsb: list[float],
    sample_s: tuple[float, ...] = (),
    band_lsb: float | None = None,
) -> Transition:
    error_a = np.array(errors_lsb) * 2 * _REFERENCE_A
    return code_transition(
        before_code=3,
        after_code=4,
        time=np.arange(-1, len(errors_lsb) - 1, dtype=float) * 1e-9,
        outp_a=4 * _REFERENCE_A + error_a / 2,
        outn_a=4 * _REFERENCE_A - error_a / 2,
        bias_voltage_v=np.array([0.7, 0.71] + [0.7] * (len(errors_lsb) - 2)),
        final_differential_a=0.0,
        reference_a=_REFERENCE_A,
        sample_s=sample_s,
        band_lsb=band_lsb,
    )


def _fixture_block() -> Block:
    """The roles' elements: the supply, the six controls, each a source at
    0 V, the outputs' ammeters and the reference's input."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VDD", parts.vsource(_SUPPLY_V), p="vdd", n="gnd")
    for control in _CONTROLS:
        netlist.add(control, parts.vsource(0.0), p=control.lower(), n="gnd")
    netlist.add("AP", parts.vsource(0.0), p="vdd", n="outp")
    netlist.add("AN", parts.vsource(0.0), p="vdd", n="outn")
    for net in ("outp", "outn", "ibias", *(c.lower() for c in _CONTROLS)):
        netlist.add("R" + net.upper(), parts.resistor(1e3), a=net, b="gnd")
    return netlist.build("fixture", [ground("gnd")])


def _fixture() -> Fixture:
    return Fixture(fixture_view(fixture_proto(_fixture_block())))


def _parameters(**given: object) -> CodeTransitionParameters:
    found = CodeTransitionParameters(
        controls=[Source(name=name) for name in _CONTROLS],
        supply=Source(name="VDD"),
        outp=Source(name="AP"),
        outn=Source(name="AN"),
        input=Net(name="ibias"),
        before=3,
        after=4,
        rise=Quantity(value=1e-9, unit="s"),
        observe=Quantity(value=600e-9, unit="s"),
        samples=[Quantity(value=500e-9, unit="s")],
        band=Quantity(value=0.05, unit="LSB"),
        reference=Quantity(value=_REFERENCE_A, unit="A"),
    )
    for name, value in given.items():
        if isinstance(value, Quantity):
            getattr(found, name).CopyFrom(value)
        else:
            setattr(found, name, value)
    return found


class CodeTransitionTest(unittest.TestCase):
    def test_error_is_signed_interpolated_and_uses_independent_final_dc(self) -> None:
        response = _transition([2, 0.2, 0, -0.2, 0], sample_s=(5e-10, 1.5e-09))
        errors = [value_in(e, "LSB") for e in response.error]
        self.assertAlmostEqual(errors[0], 0.1)
        self.assertAlmostEqual(errors[1], -0.1)
        self.assertAlmostEqual(value_in(response.absolute_error[1], "LSB"), 0.1)
        self.assertAlmostEqual(value_in(response.bias_kick, "V"), 0.01)
        self.assertAlmostEqual(
            value_in(response.residual_charge[0], "C"), 7.5e-16, delta=1e-28
        )
        self.assertFalse(response.HasField("settling"))
        persistent = _transition([2, 0.2, 0.1, 0.1], sample_s=(2e-09,), band_lsb=0.05)
        self.assertAlmostEqual(value_in(persistent.error[0], "LSB"), 0.1)
        self.assertEqual(value_in(persistent.settling, "s"), math.inf)

    def test_settling_waits_for_the_last_excursion_after_the_edges(self) -> None:
        response = _transition([2, 0.2, 0, 0.2, 0, 0], band_lsb=0.05)
        self.assertAlmostEqual(value_in(response.settling, "s"), 3e-9)
        self.assertEqual(
            value_in(_transition([2, 0, 0, 0], band_lsb=0.05).settling, "s"), 0
        )

    def test_invalid_times_and_bands_are_refused(self) -> None:
        for after in (-1e-9, 3e-9, math.nan, math.inf):
            with self.subTest(after=after):
                with self.assertRaisesRegex(ValueError, "observation window"):
                    _transition([2, 0, 0, 0], sample_s=(after,))
        for band in (0.0, -0.05, math.nan, math.inf):
            with self.subTest(band=band):
                with self.assertRaisesRegex(ValueError, "finite and positive"):
                    _transition([2, 0, 0, 0], band_lsb=band)


class PlanTest(unittest.TestCase):
    def test_the_controls_ramp_from_code_to_code_and_the_final_code_holds(self) -> None:
        """Each control from its level at the code before to its level at
        the code after, in `rise`, after twenty ramps, the complements
        `skew` later; the transient observed past the later edges, in steps
        of at most a thousandth of the observation and 600 ps; and the
        final code's operating point at its levels."""
        skew = 0.1e-9
        transient, final = CodeTransition().plan(
            _parameters(skew=Quantity(value=skew, unit="s")), _fixture()
        )
        start, end = edges(1e-9, skew)
        self.assertEqual(
            (start, end), (20 * 1e-9 + skew, 20 * 1e-9 + skew + skew + 1e-9)
        )
        (analysis,) = transient.analyses
        assert isinstance(analysis, Tran)
        maximum = min(600e-9 / 1000, MAX_STEP_S)
        self.assertEqual(
            (analysis.step_s, analysis.stop_s, analysis.max_step_s, analysis.method),
            (min(1e-9 / 50, maximum), end + 600e-9, maximum, "gear"),
        )
        before = levels(3, 6, _SUPPLY_V)
        after = levels(4, 6, _SUPPLY_V)
        for index, ramp in enumerate(transient.drives):
            with self.subTest(control=_CONTROLS[index]):
                edge = start + (skew if index % 2 else 0.0)
                self.assertEqual(ramp.source, _CONTROLS[index])
                points = [(p.time_s, p.value) for p in ramp.value.pwl.points]
                self.assertEqual(
                    points,
                    [
                        (0.0, before[index]),
                        (edge, before[index]),
                        (edge + 1e-9, after[index]),
                    ],
                )
        self.assertEqual([type(a) for a in final.analyses], [Op])
        self.assertEqual(
            [(drive.source, drive.value.dc) for drive in final.drives],
            list(zip(_CONTROLS, after)),
        )

    def test_a_finer_step_and_trapezoidal_integration_where_given(self) -> None:
        (transient, _) = CodeTransition().plan(
            _parameters(max_step=Quantity(value=20e-12, unit="s"), trapezoidal=True),
            _fixture(),
        )
        (analysis,) = transient.analyses
        assert isinstance(analysis, Tran)
        self.assertEqual(
            (analysis.max_step_s, analysis.method), (20e-12, "trapezoidal")
        )

    def test_codes_and_times_are_refused_where_they_mean_nothing(self) -> None:
        for given, words in (
            ({"after": 3}, "different codes"),
            ({"after": 8}, "a code from 0 to 7"),
            ({"rise": Quantity(value=0.0, unit="s")}, "finite and positive"),
            ({"max_step": Quantity(value=-1e-12, unit="s")}, "finite and positive"),
        ):
            with self.subTest(given=given):
                with self.assertRaisesRegex(ValueError, words):
                    CodeTransition().plan(_parameters(**given), _fixture())


def _dynamic_block(
    *,
    tail_c_f: float = 20e-15,
    tail_r_ohm: float = 1e5,
    tail_to: str = "outp",
) -> Block:
    """A passive DAC fixture whose control edges steer current into `outp`
    and `outn`, draw switching charge from `VC`, kick `ibias` through a
    coupling capacitor, and leave an RC settling tail on `tail_to`."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VDD", parts.vsource(_SUPPLY_V), p="vdd", n="gnd")
    for control in _CONTROLS:
        netlist.add(control, parts.vsource(0.0), p=control.lower(), n="gnd")
    netlist.add("AP", parts.vsource(0.0), p="vdd", n="outp")
    netlist.add("AN", parts.vsource(0.0), p="vdd", n="outn")
    for net in ("outp", "outn", *(c.lower() for c in _CONTROLS)):
        netlist.add("R" + net.upper(), parts.resistor(1e5), a=net, b="gnd")
    # Static code-dependent differential steering from VC / VCN.
    netlist.add("RSTEERP", parts.resistor(3.3e5), a="outp", b="vc")
    netlist.add("RSTEERN", parts.resistor(3.3e5), a="outn", b="vcn")
    # RC transient tail on `tail_to` (tau = tail_r_ohm * tail_c_f), switching
    # load on VC, and capacitive kick into ibias.
    netlist.add("RTAIL", parts.resistor(tail_r_ohm), a="vc", b="tail")
    netlist.add("CTAIL", parts.capacitor(tail_c_f), a="tail", b=tail_to)
    netlist.add("CLOAD", parts.capacitor(100e-15), a="vc", b="gnd")
    netlist.add("RBIAS", parts.resistor(1e5), a="ibias", b="gnd")
    netlist.add("CBIAS", parts.capacitor(200e-15), a="ibias", b="gnd")
    netlist.add("CKICK", parts.capacitor(20e-15), a="vc", b="ibias")
    return netlist.build("dynamic_dac", [ground("gnd")])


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


def _assert_contains_samples(
    test: unittest.TestCase,
    curve: Curve,
    ext_t: np.ndarray,
    ext_y: np.ndarray,
    *,
    atol: float,
) -> None:
    """Checks that `curve` has strictly increasing finite abscissae containing
    every transient sample `(ext_t, ext_y)` that `extract` read."""
    cx = np.asarray(curve.x, dtype=np.float64)
    cy = np.asarray(curve.y, dtype=np.float64)
    test.assertTrue(np.all(np.isfinite(cx)))
    test.assertTrue(np.all(np.isfinite(cy)))
    test.assertTrue(np.all(np.diff(cx) > 0))
    idx = np.searchsorted(cx, ext_t)
    test.assertTrue(bool(np.all(idx < len(cx))))
    np.testing.assert_array_equal(cx[idx], ext_t)
    np.testing.assert_allclose(cy[idx], ext_y, atol=atol)


def _min_abs_on_interval(
    ext_t: np.ndarray, ext_y: np.ndarray, lo: float, hi: float
) -> float:
    """Smallest `|y|` of the piecewise-linear trace `(ext_t, ext_y)` on
    `[lo, hi]`, returning `0.0` if it touches or crosses zero there."""
    inside = (ext_t > lo) & (ext_t < hi)
    xs = np.concatenate(([lo], ext_t[inside], [hi]))
    ys = np.interp(xs, ext_t, ext_y)
    if len(ys) >= 2 and bool(np.any(ys[:-1] * ys[1:] <= 0.0)):
        return 0.0
    return float(np.min(np.abs(ys)))


def _run_program_with_results(
    parameters: CodeTransitionParameters, testbench: Block
) -> tuple[Transition, Figure, Results]:
    """Plans, simulates, extracts and shows `parameters` on `testbench`
    through `code_transition_program`, also returning the raw `Results`."""
    fixture = fixture_proto(testbench)
    view = fixture_view(fixture, _PDK.descriptor)
    path = program(_PROGRAM)

    def call(request: protocol_pb2.Request) -> protocol_pb2.Response:
        requests = protocol_pb2.Requests(
            views={"dac": view},
            requests=[request],
        )
        responses = run(path, requests)
        if request.WhichOneof("call") in ("plan", "advance"):
            compile_inputs = protocol_pb2.CompileInputs(
                pdk=_PDK.descriptor,
                fixtures={"dac": fixture},
                calls=[
                    protocol_pb2.CompileCall(
                        id=request.id,
                        fixture="dac",
                        condition=condition_proto(_CONDITION),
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
            fixture="dac",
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
            fixture="dac",
            extract=protocol_pb2.Extract(results=results),
        )
    )
    assert extracted.WhichOneof("outcome") == "result", extracted
    shown = call(
        protocol_pb2.Request(
            id="show",
            parameters=pack(parameters),
            fixture="dac",
            show=protocol_pb2.Show(results=results, result=extracted.result),
        )
    )
    assert shown.WhichOneof("outcome") == "figure", shown
    return (
        unpack(extracted.result, Transition),
        shown.figure,
        results_of(results, protocol_pb2.Extract().state),
    )


def _run_program(
    parameters: CodeTransitionParameters, testbench: Block
) -> tuple[Transition, Figure]:
    """Plans, simulates, extracts and shows `parameters` on `testbench`
    through `code_transition_program`."""
    found, shown, _ = _run_program_with_results(parameters, testbench)
    return found, shown


def _assert_placed_markers_in_open(test: unittest.TestCase, fig: Figure) -> None:
    """Checks that every marker of a field placed on a panel lies inside that
    panel's opening ranges when set."""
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


class CodeTransitionShowTest(unittest.TestCase):
    def test_show_through_program_matches_extract_and_lists_gaps(self) -> None:
        params = _parameters(
            observe=Quantity(value=100e-9, unit="s"),
            skew=Quantity(value=0.2e-9, unit="s"),
        )
        del params.samples[:]
        params.samples.add(value=50e-9, unit="s")
        found, shown, sim_results = _run_program_with_results(params, _dynamic_block())
        self.assertFalse(shown.shared_x)
        self.assertFalse(shown.HasField("open_x"))
        self.assertEqual(len(shown.panels), 5)
        p_signed, p_mag, p_bias, p_energy, p_charge = shown.panels
        self.assertEqual(
            [(p.x.label, p.x.unit, p.y.label, p.y.unit) for p in shown.panels],
            [
                ("time from last edge", "s", "differential error", "LSB"),
                ("time from last edge", "s", "differential error magnitude", "LSB"),
                ("time from last edge", "s", "reference input departure", "V"),
                ("time from last edge", "s", "driver energy", "J"),
                ("time from last edge", "s", "residual charge", "C"),
            ],
        )
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in shown.fields],
            [
                ("settling", 0, Side.X),
                ("absolute_error", 1, Side.Y),
                ("bias_kick", 2, Side.Y),
                ("drive_energy", 3, Side.Y),
                ("residual_charge", 4, Side.Y),
            ],
        )

        # Every transient sample `extract` read is present on the signed error,
        # error magnitude, and bias departure curves with matching ordinates;
        # inserted knots lie on the linearly interpolated waveform, and each
        # magnitude curve agrees at every vertex, midpoint, and zero crossing.
        ext_t = np.asarray(found.time, dtype=np.float64)
        ext_diff = np.asarray(found.differential, dtype=np.float64)
        final_diff = value_in(found.final_differential, "A")
        ext_err = (ext_diff - final_diff) / (2.0 * _REFERENCE_A)
        ext_bias_signed = (
            np.asarray(found.bias_voltage, dtype=np.float64) - found.bias_voltage[0]
        )
        sx = np.asarray(p_signed.curves[0].x, dtype=np.float64)
        sy = np.asarray(p_signed.curves[0].y, dtype=np.float64)
        _assert_contains_samples(self, p_signed.curves[0], ext_t, ext_err, atol=1e-9)
        np.testing.assert_allclose(sy, np.interp(sx, ext_t, ext_err), atol=1e-9)
        _assert_contains_samples(
            self, p_mag.curves[0], ext_t, np.abs(ext_err), atol=1e-9
        )
        _assert_magnitude_curve_matches(
            self, p_mag.curves[0], ext_t, ext_err, atol=1e-9
        )
        _assert_contains_samples(
            self, p_bias.curves[0], ext_t, np.abs(ext_bias_signed), atol=1e-12
        )
        _assert_magnitude_curve_matches(
            self, p_bias.curves[0], ext_t, ext_bias_signed, atol=1e-12
        )
        for panel in (p_signed, p_mag, p_bias, p_energy):
            self.assertAlmostEqual(panel.curves[0].x[0], ext_t[0], places=15)
            self.assertAlmostEqual(panel.curves[0].x[-1], ext_t[-1], places=15)
        self.assertAlmostEqual(p_charge.curves[0].x[0], 0.0, places=15)
        self.assertAlmostEqual(p_charge.curves[0].x[-1], ext_t[-1], places=15)
        self.assertNotIn("crop", shown.caption.lower())
        self.assertNotIn("zoom", shown.caption.lower())

        # Check every knot (and interior spot checks via `analysis.integral`)
        # of the running driver energy against independent integrals of the
        # saved driver currents.
        (tran_result,) = sim_results.sessions[0]
        raw_t = np.asarray(tran_result.x, dtype=np.float64)
        total_drawn = np.zeros_like(raw_t, dtype=np.float64)
        for source in ("VDD", *_CONTROLS):
            total_drawn = total_drawn + np.maximum(-np.real(tran_result.i(source)), 0.0)
        ex = np.asarray(p_energy.curves[0].x, dtype=np.float64)
        ey = np.asarray(p_energy.curves[0].y, dtype=np.float64)
        self.assertEqual(len(ex), len(raw_t))
        expected_energy = _SUPPLY_V * np.concatenate(
            (
                [0.0],
                np.cumsum(np.diff(raw_t) * (total_drawn[1:] + total_drawn[:-1]) / 2),
            )
        )
        np.testing.assert_allclose(ey, expected_energy, rtol=1e-9, atol=1e-18)
        self.assertTrue(np.all(np.diff(ey) >= -1e-24))
        interior_e = [int(len(raw_t) * frac) for frac in (0.1, 0.25, 0.5, 0.75)]
        for k in interior_e:
            expected_e = _SUPPLY_V * analysis.integral(
                raw_t, total_drawn, float(raw_t[0]), float(raw_t[k])
            )
            self.assertAlmostEqual(float(ey[k]), expected_e, delta=1e-18)
        self.assertGreater(float(ey[interior_e[-1]]), 0.0)

        # Check every knot (and interior spot checks via `analysis.integral`)
        # of the residual charge curve against independent integrals of
        # `differential - final_differential` from 0 s.
        qx = np.asarray(p_charge.curves[0].x, dtype=np.float64)
        qy = np.asarray(p_charge.curves[0].y, dtype=np.float64)
        self.assertGreater(len(qx), 20)
        q_curr = np.interp(qx, ext_t, ext_diff - final_diff)
        expected_charge = np.concatenate(
            ([0.0], np.cumsum(np.diff(qx) * (q_curr[1:] + q_curr[:-1]) / 2))
        )
        np.testing.assert_allclose(qy, expected_charge, rtol=1e-9, atol=1e-22)
        interior_q = [int(len(qx) * frac) for frac in (0.1, 0.25, 0.6, 0.85)]
        nonzero_interior = 0
        for k in interior_q:
            expected_q = analysis.integral(
                ext_t, ext_diff - final_diff, 0.0, float(qx[k])
            )
            self.assertAlmostEqual(float(qy[k]), expected_q, delta=1e-22)
            if abs(expected_q) > 1e-20:
                nonzero_interior += 1
        self.assertGreater(nonzero_interior, 0)
        # Panel 1 keeps its band and sample reference lines unlabelled so they
        # do not collide with limits placed on y (`absolute_error`), while
        # panel 0 labels ±band and last edge, and panel 4 labels sample.
        self.assertEqual(
            [(r.axis, r.value, r.label) for r in p_mag.references],
            [(Side.Y, 0.05, ""), (Side.X, 50e-9, "")],
        )
        self.assertEqual(
            [(r.axis, r.value, r.label) for r in p_signed.references],
            [
                (Side.Y, 0.05, "±0.05 LSB"),
                (Side.Y, -0.05, ""),
                (Side.X, 0.0, "last edge"),
            ],
        )
        self.assertEqual(
            [(r.axis, r.value, r.label) for r in p_charge.references],
            [(Side.Y, 0.0, "0 C"), (Side.X, 50e-9, "sample")],
        )

        # Every marker agrees with `extract` and lies on its curve.
        settling_s = value_in(found.settling, "s")
        self.assertTrue(math.isfinite(settling_s) and settling_s > 0.0)
        (settle_m,) = p_signed.markers
        self.assertEqual(settle_m.field, "settling")
        self.assertEqual(settle_m.label, "settling")
        self.assertAlmostEqual(settle_m.x, settling_s, places=15)
        self.assertAlmostEqual(
            settle_m.y, _curve_y_at(p_signed.curves[0], settle_m.x), places=9
        )

        (abs_m,) = p_mag.markers
        self.assertEqual(
            (abs_m.field, abs_m.key, abs_m.label), ("absolute_error", "0", "sample")
        )
        self.assertAlmostEqual(abs_m.x, 50e-9, places=15)
        self.assertAlmostEqual(
            abs_m.y, value_in(found.absolute_error[0], "LSB"), places=12
        )
        self.assertAlmostEqual(
            abs_m.y, _curve_y_at(p_mag.curves[0], abs_m.x), places=12
        )

        (kick_m,) = p_bias.markers
        self.assertEqual(kick_m.field, "bias_kick")
        self.assertAlmostEqual(kick_m.y, value_in(found.bias_kick, "V"), places=12)
        self.assertGreater(kick_m.y, 0.0)
        self.assertAlmostEqual(
            kick_m.y, _curve_y_at(p_bias.curves[0], kick_m.x), places=12
        )

        (energy_m,) = p_energy.markers
        self.assertEqual(energy_m.field, "drive_energy")
        self.assertAlmostEqual(energy_m.x, ext_t[-1], places=15)
        self.assertAlmostEqual(energy_m.y, value_in(found.drive_energy, "J"), places=18)
        self.assertGreater(energy_m.y, 0.0)
        self.assertEqual(p_energy.curves[0].y[-1], energy_m.y)
        self.assertAlmostEqual(
            energy_m.y, _curve_y_at(p_energy.curves[0], energy_m.x), places=18
        )

        (charge_m,) = p_charge.markers
        self.assertEqual(
            (charge_m.field, charge_m.key, charge_m.label),
            ("residual_charge", "0", "sample"),
        )
        self.assertAlmostEqual(charge_m.x, 50e-9, places=15)
        self.assertAlmostEqual(
            charge_m.y, value_in(found.residual_charge[0], "C"), places=20
        )
        self.assertAlmostEqual(
            charge_m.y, _curve_y_at(p_charge.curves[0], charge_m.x), places=20
        )

        # Opening ranges match the stated rules and enclose every placed marker.
        edge_span = 1e-9 + 0.2e-9
        expected_x_hi = min(float(ext_t[-1]), max(5.0 * edge_span, 2.5 * settling_s))
        expected_x_lo = max(
            float(ext_t[0]),
            -edge_span - max(edge_span, 0.1 * max(expected_x_hi, edge_span)),
        )
        self.assertTrue(p_signed.HasField("open_x"))
        self.assertAlmostEqual(p_signed.open_x.low, expected_x_lo, places=15)
        self.assertAlmostEqual(p_signed.open_x.high, expected_x_hi, places=15)
        self.assertTrue(p_signed.HasField("open_y"))
        self.assertAlmostEqual(p_signed.open_y.low, -0.15, places=12)
        self.assertAlmostEqual(p_signed.open_y.high, 0.15, places=12)

        self.assertFalse(p_mag.HasField("open_x"))
        self.assertTrue(p_mag.HasField("open_y"))
        self.assertEqual(p_mag.open_y.low, 0.0)
        self.assertAlmostEqual(
            p_mag.open_y.high,
            3.0 * max(0.05, value_in(found.absolute_error[0], "LSB")),
            places=12,
        )

        departure = np.abs(ext_bias_signed)
        bias_kick_v = value_in(found.bias_kick, "V")
        t_kick = float(ext_t[int(np.argmax(departure))])
        above = np.nonzero(departure >= 0.05 * bias_kick_v)[0]
        tail_t = float(ext_t[int(above[-1])]) if len(above) > 0 else t_kick
        expected_kick_hi = min(
            float(ext_t[-1]),
            max(1.5 * tail_t, t_kick + 5.0 * edge_span, 5.0 * edge_span),
        )
        if expected_kick_hi >= 0.85 * float(ext_t[-1]):
            expected_kick_hi = float(ext_t[-1])
        expected_kick_lo = max(
            float(ext_t[0]),
            min(
                -edge_span
                - max(
                    edge_span,
                    0.05 * max(expected_kick_hi - min(0.0, t_kick), edge_span),
                ),
                t_kick - edge_span,
            ),
        )
        expected_kick_lo = min(expected_kick_lo, t_kick)
        expected_kick_hi = max(expected_kick_hi, t_kick)
        self.assertTrue(p_bias.HasField("open_x"))
        self.assertAlmostEqual(p_bias.open_x.low, expected_kick_lo, places=15)
        self.assertAlmostEqual(p_bias.open_x.high, expected_kick_hi, places=15)
        self.assertFalse(p_bias.HasField("open_y"))

        self.assertFalse(p_energy.HasField("open_x"))
        self.assertTrue(p_energy.HasField("open_y"))
        self.assertEqual(p_energy.open_y.low, 0.0)
        self.assertAlmostEqual(
            p_energy.open_y.high,
            1.25 * value_in(found.drive_energy, "J"),
            places=18,
        )

        self.assertFalse(p_charge.HasField("open_x"))
        self.assertFalse(p_charge.HasField("open_y"))
        _assert_placed_markers_in_open(self, shown)

        # Every Quantity field of CodeTransition (singular and repeated) is
        # placed or explicitly listed here with why not.
        unplaced = {
            "final_differential": (
                "DC operating-point reference subtracted from the transient "
                "differential current so the error panels read in nominal LSB "
                "about 0"
            ),
            "error": (
                "signed sample error; panel 0 shows the signed differential "
                "error with settling while panel 1 places absolute_error, the "
                "magnitude the spec bounds, on a non-negative axis"
            ),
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

    def test_show_handles_no_band_and_no_samples(self) -> None:
        params = _parameters(observe=Quantity(value=50e-9, unit="s"))
        params.ClearField("band")
        del params.samples[:]
        found, shown = _run_program(params, _dynamic_block())
        self.assertFalse(found.HasField("settling"))
        self.assertEqual(len(found.absolute_error), 0)
        self.assertEqual(len(found.residual_charge), 0)
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in shown.fields],
            [("bias_kick", 2, Side.Y), ("drive_energy", 3, Side.Y)],
        )
        self.assertEqual(list(shown.panels[0].markers), [])
        self.assertEqual(list(shown.panels[1].markers), [])
        self.assertEqual(list(shown.panels[4].markers), [])
        self.assertEqual(
            [(r.axis, r.value, r.label) for r in shown.panels[0].references[:1]],
            [(Side.Y, 0.0, "0 LSB")],
        )
        self.assertTrue(np.all(np.isfinite(shown.panels[0].curves[0].y)))
        # With neither band nor samples: panel 0 opens x on 10 edge spans and
        # leaves y whole; panel 1 leaves both axes whole.
        self.assertTrue(shown.panels[0].HasField("open_x"))
        self.assertAlmostEqual(shown.panels[0].open_x.low, -2e-9, places=15)
        self.assertAlmostEqual(shown.panels[0].open_x.high, 10e-9, places=15)
        self.assertFalse(shown.panels[0].HasField("open_y"))
        self.assertFalse(shown.panels[1].HasField("open_x"))
        self.assertFalse(shown.panels[1].HasField("open_y"))
        _assert_placed_markers_in_open(self, shown)
        # Caption must not claim settling, absolute_error, or dashed lines when
        # neither band nor samples are requested.
        self.assertNotIn("with settling", shown.caption)
        self.assertNotIn("absolute_error", shown.caption)
        self.assertNotIn("dashed", shown.caption.lower())

        # Band only: mentions settling and its dashed line, not absolute_error.
        band_only = _parameters(observe=Quantity(value=50e-9, unit="s"))
        del band_only.samples[:]
        _, shown_band = _run_program(band_only, _dynamic_block())
        self.assertTrue(shown_band.panels[0].HasField("open_x"))
        self.assertTrue(shown_band.panels[0].HasField("open_y"))
        self.assertAlmostEqual(shown_band.panels[0].open_y.high, 0.15, places=12)
        self.assertTrue(shown_band.panels[1].HasField("open_y"))
        self.assertAlmostEqual(shown_band.panels[1].open_y.high, 0.15, places=12)
        _assert_placed_markers_in_open(self, shown_band)
        self.assertIn("with settling;", shown_band.caption)
        self.assertNotIn("absolute_error", shown_band.caption)
        self.assertIn(
            "a dashed line on the error magnitude panel marks the settling band.",
            shown_band.caption.lower(),
        )

        # Samples only: mentions absolute_error and its dashed line, not settling.
        sample_only = _parameters(observe=Quantity(value=50e-9, unit="s"))
        sample_only.ClearField("band")
        del sample_only.samples[:]
        sample_only.samples.add(value=25e-9, unit="s")
        found_sample, shown_sample = _run_program(sample_only, _dynamic_block())
        sample_err = value_in(found_sample.absolute_error[0], "LSB")
        self.assertGreater(sample_err, 0.0)
        ext_t_s = np.asarray(found_sample.time, dtype=np.float64)
        ext_err_s = (
            np.asarray(found_sample.differential, dtype=np.float64)
            - value_in(found_sample.final_differential, "A")
        ) / (2.0 * _REFERENCE_A)
        self.assertTrue(shown_sample.panels[0].HasField("open_x"))
        self.assertAlmostEqual(shown_sample.panels[0].open_x.low, -2e-9, places=15)
        self.assertAlmostEqual(shown_sample.panels[0].open_x.high, 10e-9, places=15)
        expected_p0_hi = 3.0 * max(
            sample_err, _min_abs_on_interval(ext_t_s, ext_err_s, -2e-9, 10e-9)
        )
        self.assertTrue(shown_sample.panels[0].HasField("open_y"))
        self.assertAlmostEqual(
            shown_sample.panels[0].open_y.low, -expected_p0_hi, places=12
        )
        self.assertAlmostEqual(
            shown_sample.panels[0].open_y.high, expected_p0_hi, places=12
        )
        self.assertTrue(shown_sample.panels[1].HasField("open_y"))
        self.assertEqual(shown_sample.panels[1].open_y.low, 0.0)
        self.assertAlmostEqual(
            shown_sample.panels[1].open_y.high, 3.0 * sample_err, places=12
        )
        (sample_m,) = shown_sample.panels[1].markers
        self.assertEqual(
            (sample_m.field, sample_m.key, sample_m.label),
            ("absolute_error", "0", "sample"),
        )
        self.assertAlmostEqual(sample_m.x, 25e-9, places=15)
        self.assertAlmostEqual(sample_m.y, sample_err, places=12)
        self.assertAlmostEqual(
            sample_m.y,
            _curve_y_at(shown_sample.panels[1].curves[0], 25e-9),
            places=12,
        )
        _assert_placed_markers_in_open(self, shown_sample)
        self.assertIn("with absolute_error;", shown_sample.caption)
        self.assertNotIn("with settling", shown_sample.caption)
        self.assertIn(
            "a dashed line on the error magnitude panel marks the sample time.",
            shown_sample.caption.lower(),
        )

    def test_show_handles_zero_settling_and_zero_kick(self) -> None:
        # Pure resistive `_fixture()` has no coupling to outp, outn or ibias:
        # settling = 0 s and bias_kick = 0 V.
        params = _parameters(observe=Quantity(value=50e-9, unit="s"))
        del params.samples[:]
        params.samples.add(value=25e-9, unit="s")
        found, shown = _run_program(params, _fixture_block())
        self.assertEqual(value_in(found.settling, "s"), 0.0)
        self.assertEqual(value_in(found.bias_kick, "V"), 0.0)
        (settle_m,) = shown.panels[0].markers
        self.assertEqual(
            (settle_m.field, settle_m.x, settle_m.y), ("settling", 0.0, 0.0)
        )
        self.assertAlmostEqual(
            settle_m.y, _curve_y_at(shown.panels[0].curves[0], 0.0), places=12
        )
        self.assertEqual(
            [m for m in shown.panels[1].markers if m.field == "settling"], []
        )
        (kick_m,) = shown.panels[2].markers
        self.assertEqual((kick_m.x, kick_m.y), (0.0, 0.0))
        self.assertAlmostEqual(
            kick_m.y, _curve_y_at(shown.panels[2].curves[0], 0.0), places=12
        )
        self.assertTrue(shown.panels[0].HasField("open_x"))
        self.assertAlmostEqual(shown.panels[0].open_x.low, -2e-9, places=15)
        self.assertAlmostEqual(shown.panels[0].open_x.high, 5e-9, places=15)
        self.assertTrue(shown.panels[0].HasField("open_y"))
        self.assertTrue(shown.panels[2].HasField("open_x"))
        self.assertAlmostEqual(shown.panels[2].open_x.low, -2e-9, places=15)
        self.assertAlmostEqual(shown.panels[2].open_x.high, 10e-9, places=15)
        self.assertLess(shown.panels[2].open_x.high, float(found.time[-1]))
        _assert_placed_markers_in_open(self, shown)

        # Pure resistive steering with no tail capacitor has a large pre-edge
        # error that finishes ramping at t = 0 s, giving settling = 0 s while
        # the curve still covers the full transient cleanly on both error panels.
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VDD", parts.vsource(_SUPPLY_V), p="vdd", n="gnd")
        for control in _CONTROLS:
            netlist.add(control, parts.vsource(0.0), p=control.lower(), n="gnd")
        netlist.add("AP", parts.vsource(0.0), p="vdd", n="outp")
        netlist.add("AN", parts.vsource(0.0), p="vdd", n="outn")
        for net in ("outp", "outn", "ibias", *(c.lower() for c in _CONTROLS)):
            netlist.add("R" + net.upper(), parts.resistor(1e5), a=net, b="gnd")
        netlist.add("RSTEERP", parts.resistor(3.3e5), a="outp", b="vc")
        netlist.add("RSTEERN", parts.resistor(3.3e5), a="outn", b="vcn")
        found_r, shown_r = _run_program(
            params, netlist.build("resistive_steer", [ground("gnd")])
        )
        self.assertEqual(value_in(found_r.settling, "s"), 0.0)
        (settle_mr,) = shown_r.panels[0].markers
        self.assertEqual((settle_mr.field, settle_mr.x), ("settling", 0.0))
        self.assertAlmostEqual(
            settle_mr.y, _curve_y_at(shown_r.panels[0].curves[0], 0.0), places=12
        )
        self.assertAlmostEqual(
            shown_r.panels[0].curves[0].x[0], found_r.time[0], places=15
        )
        self.assertAlmostEqual(
            shown_r.panels[0].curves[0].x[-1], found_r.time[-1], places=15
        )
        _assert_placed_markers_in_open(self, shown_r)

    def test_show_handles_infinite_settling(self) -> None:
        # Slow RC tail (tau = 500 ns) observed for 20 ns stays outside 0.05 LSB,
        # and its sample error at 10 ns is well above the 0.05 LSB band.
        params = _parameters(observe=Quantity(value=20e-9, unit="s"))
        del params.samples[:]
        params.samples.add(value=10e-9, unit="s")
        found, shown = _run_program(
            params, _dynamic_block(tail_c_f=1e-12, tail_r_ohm=5e5)
        )
        self.assertEqual(value_in(found.settling, "s"), math.inf)
        sample_err = value_in(found.absolute_error[0], "LSB")
        self.assertGreater(sample_err, 0.05)
        # `settling` stays placed on panel 0 x so a failing condition still
        # draws its limit, with no settling marker and a caption note.
        self.assertIn(
            ("settling", 0, Side.X), [(f.field, f.panel, f.axis) for f in shown.fields]
        )
        self.assertEqual(list(shown.panels[0].markers), [])
        self.assertEqual(
            [m for m in shown.panels[1].markers if m.field == "settling"], []
        )
        # Panel 0 opens on 10 edge spans in x and ±3 times the band (widened
        # if needed to intersect the curve on that x interval); panel 1 opens
        # y on 0 to 3 times the sample error (which exceeds the 0.05 LSB band).
        ext_t_inf = np.asarray(found.time, dtype=np.float64)
        ext_err_inf = (
            np.asarray(found.differential, dtype=np.float64)
            - value_in(found.final_differential, "A")
        ) / (2.0 * _REFERENCE_A)
        expected_p0_inf = 3.0 * max(
            0.05, _min_abs_on_interval(ext_t_inf, ext_err_inf, -2e-9, 10e-9)
        )
        self.assertTrue(shown.panels[0].HasField("open_x"))
        self.assertAlmostEqual(shown.panels[0].open_x.low, -2e-9, places=15)
        self.assertAlmostEqual(shown.panels[0].open_x.high, 10e-9, places=15)
        self.assertTrue(shown.panels[0].HasField("open_y"))
        self.assertAlmostEqual(shown.panels[0].open_y.low, -expected_p0_inf, places=12)
        self.assertAlmostEqual(shown.panels[0].open_y.high, expected_p0_inf, places=12)
        self.assertTrue(shown.panels[1].HasField("open_y"))
        self.assertEqual(shown.panels[1].open_y.low, 0.0)
        self.assertAlmostEqual(shown.panels[1].open_y.high, 3.0 * sample_err, places=12)
        _assert_placed_markers_in_open(self, shown)
        self.assertNotIn("with settling", shown.caption)
        self.assertIn("did not stay within the band", shown.caption)

        # Unsettled with no samples and no zero crossing: placing the 1 pF tail
        # capacitor on `outn` keeps `|error|` well above 0.05 LSB across the
        # entire 1 µs observation, with a much larger minimum inside panel 0's
        # opening x interval `[-2 ns, 10 ns]` than over the whole trace, so
        # both panels exercise their widening branches distinctly.
        params_no_samp = _parameters(observe=Quantity(value=1e-6, unit="s"))
        del params_no_samp.samples[:]
        found_ns, shown_ns = _run_program(
            params_no_samp,
            _dynamic_block(tail_c_f=1e-12, tail_r_ohm=5e5, tail_to="outn"),
        )
        self.assertEqual(value_in(found_ns.settling, "s"), math.inf)
        ext_t_w = np.asarray(found_ns.time, dtype=np.float64)
        ext_err_w = (
            np.asarray(found_ns.differential, dtype=np.float64)
            - value_in(found_ns.final_differential, "A")
        ) / (2.0 * _REFERENCE_A)
        min_in_open = _min_abs_on_interval(ext_t_w, ext_err_w, -2e-9, 10e-9)
        min_whole = float(np.min(np.abs(ext_err_w)))
        self.assertGreater(min_whole, 0.05)
        self.assertGreater(min_in_open, min_whole)
        p0_w, p1_w = shown_ns.panels[0], shown_ns.panels[1]
        self.assertTrue(p0_w.HasField("open_x"))
        self.assertAlmostEqual(p0_w.open_x.low, -2e-9, places=15)
        self.assertAlmostEqual(p0_w.open_x.high, 10e-9, places=15)
        self.assertTrue(p0_w.HasField("open_y"))
        self.assertAlmostEqual(p0_w.open_y.low, -3.0 * min_in_open, places=12)
        self.assertAlmostEqual(p0_w.open_y.high, 3.0 * min_in_open, places=12)
        self.assertTrue(p1_w.HasField("open_y"))
        self.assertEqual(p1_w.open_y.low, 0.0)
        self.assertAlmostEqual(p1_w.open_y.high, 3.0 * min_whole, places=12)
        self.assertGreater(p0_w.open_y.high, p1_w.open_y.high)
        _assert_placed_markers_in_open(self, shown_ns)

    def test_show_inserts_zero_crossings_on_error_and_bias_magnitude_curves(
        self,
    ) -> None:
        # Opposite-polarity coupling from skewed vcn -> ibias and a coupling
        # capacitor from vcn -> outp force both differential error and bias
        # departure to reverse sign between simulator samples.
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VDD", parts.vsource(_SUPPLY_V), p="vdd", n="gnd")
        for control in _CONTROLS:
            netlist.add(control, parts.vsource(0.0), p=control.lower(), n="gnd")
        netlist.add("AP", parts.vsource(0.0), p="vdd", n="outp")
        netlist.add("AN", parts.vsource(0.0), p="vdd", n="outn")
        for net in ("outp", "outn", *(c.lower() for c in _CONTROLS)):
            netlist.add("R" + net.upper(), parts.resistor(1e5), a=net, b="gnd")
        netlist.add("RSTEERP", parts.resistor(3.3e5), a="outp", b="vc")
        netlist.add("RSTEERN", parts.resistor(3.3e5), a="outn", b="vcn")
        # Coupling from rising vc -> outp overshoots below the final
        # differential current so signed_err crosses 0 LSB, and skewed vc /
        # vcn coupling forces ibias across 0 V.
        netlist.add("RTAIL", parts.resistor(5e4), a="vc", b="tail")
        netlist.add("CTAIL", parts.capacitor(60e-15), a="tail", b="outp")
        netlist.add("RBIAS", parts.resistor(1e5), a="ibias", b="gnd")
        netlist.add("CBIAS", parts.capacitor(200e-15), a="ibias", b="gnd")
        netlist.add("CKICKP", parts.capacitor(20e-15), a="vc", b="ibias")
        netlist.add("CKICKN", parts.capacitor(45e-15), a="vcn", b="ibias")
        bipolar = netlist.build("bipolar_dac", [ground("gnd")])
        params = _parameters(
            observe=Quantity(value=50e-9, unit="s"),
            skew=Quantity(value=0.4e-9, unit="s"),
        )
        del params.samples[:]
        params.samples.add(value=25e-9, unit="s")
        found, shown = _run_program(params, bipolar)
        ext_t = np.asarray(found.time, dtype=np.float64)
        ext_diff = np.asarray(found.differential, dtype=np.float64)
        final_diff = value_in(found.final_differential, "A")
        ext_err = (ext_diff - final_diff) / (2.0 * _REFERENCE_A)
        ext_bias = (
            np.asarray(found.bias_voltage, dtype=np.float64) - found.bias_voltage[0]
        )
        _assert_magnitude_curve_matches(
            self,
            shown.panels[1].curves[0],
            ext_t,
            ext_err,
            atol=1e-9,
            require_crossing=True,
        )
        _assert_magnitude_curve_matches(
            self,
            shown.panels[2].curves[0],
            ext_t,
            ext_bias,
            atol=1e-12,
            require_crossing=True,
        )

    def test_show_emits_sample_reference_at_window_end_and_matches_caption(
        self,
    ) -> None:
        # Sample right at the observation window's end (100 ns) still emits
        # its dashed vertical reference on panels 1 and 4 so the caption stays
        # true.
        params = _parameters(observe=Quantity(value=100e-9, unit="s"))
        del params.samples[:]
        params.samples.add(value=100e-9, unit="s")
        _, shown = _run_program(params, _dynamic_block())
        p_mag, p_charge = shown.panels[1], shown.panels[4]
        self.assertEqual(
            [(r.axis, r.value, r.label) for r in p_mag.references],
            [(Side.Y, 0.05, ""), (Side.X, 100e-9, "")],
        )
        self.assertEqual(
            [(r.axis, r.value, r.label) for r in p_charge.references],
            [(Side.Y, 0.0, "0 C"), (Side.X, 100e-9, "sample")],
        )
        self.assertIn(
            "dashed lines on the error magnitude panel mark the settling band and the sample time.",
            shown.caption.lower(),
        )

    def test_show_keeps_distinct_knots_for_close_samples_past_window_end(
        self,
    ) -> None:
        # Two accepted samples at the observation window's end — 20 ns and
        # 20 ns * (1 + 8e-13), both within `extract`'s 1e-12 endpoint
        # tolerance — yield distinct residual charges on a nonzero tail and
        # must each sit on their own knot of the curve.
        s0 = 20e-9
        s1 = 20e-9 * (1.0 + 8e-13)
        params = _parameters(observe=Quantity(value=s0, unit="s"))
        del params.samples[:]
        params.samples.add(value=s0, unit="s")
        params.samples.add(value=s1, unit="s")
        found, shown = _run_program(
            params, _dynamic_block(tail_c_f=1e-12, tail_r_ohm=5e5)
        )
        q0 = value_in(found.residual_charge[0], "C")
        q1 = value_in(found.residual_charge[1], "C")
        self.assertNotEqual(q0, q1)
        tol = 0.01 * abs(q1 - q0)
        p_mag, p_charge = shown.panels[1], shown.panels[4]
        charge_by_key = {m.key: m for m in p_charge.markers}
        for key, expected_x, expected_q in (("0", s0, q0), ("1", s1, q1)):
            m = charge_by_key[key]
            self.assertEqual(m.y, expected_q)
            self.assertAlmostEqual(_curve_y_at(p_charge.curves[0], m.x), m.y, delta=tol)
            self.assertEqual(m.x, expected_x)
        mag_by_key = {m.key: m for m in p_mag.markers if m.field == "absolute_error"}
        for key, expected_x, err_q in (
            ("0", s0, found.absolute_error[0]),
            ("1", s1, found.absolute_error[1]),
        ):
            m = mag_by_key[key]
            self.assertEqual(m.x, expected_x)
            self.assertAlmostEqual(m.y, value_in(err_q, "LSB"), places=12)
            self.assertAlmostEqual(_curve_y_at(p_mag.curves[0], m.x), m.y, places=12)

        # Identical duplicate samples share one knot and identical charges.
        dup = _parameters(observe=Quantity(value=20e-9, unit="s"))
        del dup.samples[:]
        dup.samples.add(value=10e-9, unit="s")
        dup.samples.add(value=10e-9, unit="s")
        found_d, shown_d = _run_program(dup, _dynamic_block())
        self.assertEqual(
            value_in(found_d.residual_charge[0], "C"),
            value_in(found_d.residual_charge[1], "C"),
        )
        for m in shown_d.panels[4].markers:
            self.assertAlmostEqual(
                _curve_y_at(shown_d.panels[4].curves[0], m.x), m.y, places=20
            )


if __name__ == "__main__":
    unittest.main()
