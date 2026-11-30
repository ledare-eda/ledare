# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""DecisionThreshold's brackets and figure (decision_threshold.py): unit
tests of bracket arithmetic, plus end-to-end runs through
`decision_threshold_program` on ideal-comparator simulations and synthetic
transients verifying every plotted coordinate, marker, place, opening range,
warm-up exclusion, undecided cycles, edge transitions, bound-marker matching,
call-specific captions, and missing transitions."""

from __future__ import annotations

import math
import os
import unittest

import numpy as np

from blocks.strongarm.measurements.decision_threshold import (
    decision_bracket,
    edge_scans,
    offset_bracket,
    refined_bracket,
)
from blocks.strongarm.measurements.decision_threshold_pb2 import (
    DecisionThresholdParameters,
    DecisionThresholdResult,
    DecisionThresholdState,
)
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.sim import kernel
from ledare.sim.compile import compile_pb2
from ledare.sim.simulator import _ngspice
from ledare.spec import preparation_pb2
from ledare.spec.conditions import Condition, nominal
from ledare.spec.measurements import analysis, protocol_pb2
from ledare.spec.measurements import figure as figure_lib
from ledare.spec.measurements.figure_pb2 import CurveKind, Figure, Side
from ledare.spec.measurements.framework.compile_rust import compile_responses
from ledare.spec.measurements.framework.decode import fixture_view, simulation_result
from ledare.spec.measurements.framework.protocol import (
    condition_proto,
    fixture_proto,
)
from ledare.spec.measurements.harness import program, run
from ledare.spec.measurements.protocol import (
    pack,
    results_of,
    state_proto,
    unpack,
)
from ledare.spec.measurements.roles_pb2 import Net, Source

_PDK = pdk_lib.load("gf180mcuD")
_PROGRAM = os.environ["MEASUREMENT_PROGRAM_RLOCATION"]

_V = 2.0
_T = 5e-9
_EDGE = 0.02 * _T
_COMMON = 0.5 * _V
_WIDTH = _T / 2 - _EDGE
_EDGE_POINTS = 8

# Result quantities that are not placed on any axis of the figure, with why.
_UNPLACED_QUANTITIES = {
    "half_width": (
        "half the bracket's span on the x axis, a distance rather than a "
        "position; marked with its value at the bracket's midpoint"
    ),
    "midpoint": (
        "no marker of its own: the half-width's marker stands at it, and a "
        "second label there would collide; no spec line reads it"
    ),
}


def _comparator_fixture(
    offset: float,
    gain: float,
    *,
    ground_name: str = "vss",
    pos_dc: float = _COMMON,
    neg_dc: float = _COMMON,
) -> Block:
    """A testbench fixture with supply `VDD` (`_V`), clock pulse `VCLK`
    (period `_T`, used only for cycle timing), stepped input sources `VINP`
    (DC `pos_dc`) and `VINN` (DC `neg_dc`), and an ungated VCVS `EOUT` whose
    differential output is `gain * ((v(inp) - v(inn)) - (pos_dc - neg_dc) -
    offset)`."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VDD", parts.vsource(_V), p="vdd", n=ground_name)
    netlist.add(
        "VCLK",
        parts.vsource(
            0.0,
            transient=parts.pulse(
                0.0,
                _V,
                delay_s=_T / 2,
                rise_s=_EDGE,
                fall_s=_EDGE,
                width_s=_WIDTH,
                period_s=_T,
            ),
        ),
        p="clk",
        n=ground_name,
    )
    netlist.add("VINP", parts.vsource(pos_dc), p="inp", n=ground_name)
    netlist.add("VINN", parts.vsource(neg_dc), p="inn", n=ground_name)
    netlist.add("VOFF", parts.vsource((pos_dc - neg_dc) + offset), p="shifted", n="inn")
    netlist.add("EOUT", parts.vcvs(gain), p="outp", n="outn", cp="inp", cn="shifted")
    netlist.add("ROUTP", parts.resistor(1e4), a="outp", b=ground_name)
    netlist.add("ROUTN", parts.resistor(1e4), a="outn", b=ground_name)
    return netlist.build("comparator_fixture", [ground(ground_name)])


def _parameters() -> DecisionThresholdParameters:
    return DecisionThresholdParameters(
        positive_source=Source(name="VINP"),
        negative_source=Source(name="VINN"),
        positive_output=Net(name="outp"),
        negative_output=Net(name="outn"),
        supply=Source(name="VDD"),
        clock=Source(name="VCLK"),
    )


def _call_program(
    testbench: Block,
    request: protocol_pb2.Request,
    *,
    condition: Condition | None = None,
) -> protocol_pb2.Response:
    fixture = fixture_proto(testbench)
    requests = protocol_pb2.Requests(
        views={"fixture": fixture_view(fixture, _PDK.descriptor)},
        requests=[request],
    )
    responses = run(program(_PROGRAM), requests)
    if request.WhichOneof("call") in ("plan", "advance"):
        assert condition is not None
        compile_inputs = protocol_pb2.CompileInputs(
            pdk=_PDK.descriptor,
            fixtures={"fixture": fixture},
            calls=[
                protocol_pb2.CompileCall(
                    id=request.id,
                    fixture="fixture",
                    condition=condition_proto(condition),
                )
            ],
        )
        responses = compile_responses(compile_inputs, responses)
    (response,) = responses.responses
    return response


def _simulate(
    planned: protocol_pb2.Planned,
    fixture: compile_pb2.Fixture,
) -> list[protocol_pb2.SimulationResult]:
    ngspice, environment = _ngspice()
    return [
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
        for sim in planned.simulations
    ]


def _run_staged_program(
    testbench: Block, parameters: DecisionThresholdParameters
) -> tuple[list[protocol_pb2.SimulationResult], DecisionThresholdResult, Figure]:
    """Plans, simulates, advances through all stages, extracts and shows
    `parameters` on `testbench` through `decision_threshold_program`, as the
    runner and spec view actions call it."""
    (condition,) = nominal.resolve(_PDK)
    fixture = fixture_proto(testbench)
    plan_resp = _call_program(
        testbench,
        protocol_pb2.Request(
            id="plan",
            parameters=pack(parameters),
            fixture="fixture",
            plan=protocol_pb2.Plan(),
        ),
        condition=condition,
    )
    assert plan_resp.WhichOneof("outcome") == "planned", plan_resp
    stage = plan_resp.planned
    sim_results = _simulate(stage, fixture)
    state = stage.state
    stage_number = 1
    while stage.HasField("state"):
        adv_resp = _call_program(
            testbench,
            protocol_pb2.Request(
                id=f"advance {stage_number}",
                parameters=pack(parameters),
                fixture="fixture",
                advance=protocol_pb2.Advance(
                    state=stage.state,
                    results=sim_results,
                    stage=stage_number,
                ),
            ),
            condition=condition,
        )
        outcome = adv_resp.WhichOneof("outcome")
        assert outcome in ("planned", "done"), adv_resp
        if outcome == "done":
            state = adv_resp.done
            break
        stage = adv_resp.planned
        sim_results = _simulate(stage, fixture)
        state = stage.state
        stage_number += 1
    ext_resp = _call_program(
        testbench,
        protocol_pb2.Request(
            id="extract",
            parameters=pack(parameters),
            fixture="fixture",
            extract=protocol_pb2.Extract(state=state, results=sim_results),
        ),
    )
    assert ext_resp.WhichOneof("outcome") == "result", ext_resp
    show_resp = _call_program(
        testbench,
        protocol_pb2.Request(
            id="show",
            parameters=pack(parameters),
            fixture="fixture",
            show=protocol_pb2.Show(
                state=state, results=sim_results, result=ext_resp.result
            ),
        ),
    )
    assert show_resp.WhichOneof("outcome") == "figure", show_resp
    return (
        sim_results,
        unpack(ext_resp.result, DecisionThresholdResult),
        show_resp.figure,
    )


def _run_stage3_through_advance(
    testbench: Block,
    parameters: DecisionThresholdParameters,
    fine: DecisionThresholdResult,
    sim_results: list[protocol_pb2.SimulationResult],
) -> tuple[DecisionThresholdResult, Figure]:
    """Runs stage 3's `advance`, `extract` and `show` through
    `decision_threshold_program` starting from a fine bracket `fine` and the
    two final-stage transients `sim_results`."""
    (condition,) = nominal.resolve(_PDK)
    edges_state = state_proto(
        DecisionThresholdState(
            fine=True,
            edges=True,
            lower=fine.lower.value,
            upper=fine.upper.value,
            undecided=fine.undecided,
        )
    )
    adv_resp = _call_program(
        testbench,
        protocol_pb2.Request(
            id="advance 3",
            parameters=pack(parameters),
            fixture="fixture",
            advance=protocol_pb2.Advance(
                state=edges_state,
                results=sim_results,
                stage=3,
            ),
        ),
        condition=condition,
    )
    assert adv_resp.WhichOneof("outcome") == "done", adv_resp
    ext_resp = _call_program(
        testbench,
        protocol_pb2.Request(
            id="extract",
            parameters=pack(parameters),
            fixture="fixture",
            extract=protocol_pb2.Extract(state=adv_resp.done, results=sim_results),
        ),
    )
    assert ext_resp.WhichOneof("outcome") == "result", ext_resp
    show_resp = _call_program(
        testbench,
        protocol_pb2.Request(
            id="show",
            parameters=pack(parameters),
            fixture="fixture",
            show=protocol_pb2.Show(
                state=adv_resp.done, results=sim_results, result=ext_resp.result
            ),
        ),
    )
    assert show_resp.WhichOneof("outcome") == "figure", show_resp
    return unpack(ext_resp.result, DecisionThresholdResult), show_resp.figure


def _synthetic_transient(
    cycle_inputs: list[float],
    cycle_outputs: list[float],
    *,
    pos_dc: float = _COMMON,
    neg_dc: float = _COMMON,
    eval_input_shift: float = 0.0,
) -> protocol_pb2.SimulationResult:
    """Builds a decoded transient `SimulationResult` with 1 + _EDGE_POINTS cycles
    whose `(v(inp) - v(inn)) - (pos_dc - neg_dc)` is `cycle_inputs[k]` at each
    clock rising edge and `cycle_inputs[k] + eval_input_shift` at evaluation
    end, and whose `v(outp) - v(outn)` is `0.0` at each rising edge and
    `cycle_outputs[k]` at evaluation end."""
    assert len(cycle_inputs) == len(cycle_outputs) == 1 + _EDGE_POINTS
    times: list[float] = [0.0]
    inp_v: list[float] = [pos_dc + cycle_inputs[0] / 2]
    inn_v: list[float] = [neg_dc - cycle_inputs[0] / 2]
    outp_v: list[float] = [0.0]
    outn_v: list[float] = [0.0]
    for k, (diff, out_diff) in enumerate(zip(cycle_inputs, cycle_outputs, strict=True)):
        start = _T / 2 + k * _T
        eval_end = start + _WIDTH
        eval_diff = diff + eval_input_shift
        times.extend([start, eval_end])
        inp_v.extend([pos_dc + diff / 2, pos_dc + eval_diff / 2])
        inn_v.extend([neg_dc - diff / 2, neg_dc - eval_diff / 2])
        outp_v.extend([0.0, out_diff])
        outn_v.extend([0.0, 0.0])
    times.append((1 + _EDGE_POINTS) * _T)
    inp_v.append(inp_v[-1])
    inn_v.append(inn_v[-1])
    outp_v.append(outp_v[-1])
    outn_v.append(0.0)
    return protocol_pb2.SimulationResult(
        analyses=[
            protocol_pb2.AnalysisResult(
                sweep=protocol_pb2.Series(real=times),
                voltages=[
                    protocol_pb2.Named(
                        name="inp", values=protocol_pb2.Series(real=inp_v)
                    ),
                    protocol_pb2.Named(
                        name="inn", values=protocol_pb2.Series(real=inn_v)
                    ),
                    protocol_pb2.Named(
                        name="outp", values=protocol_pb2.Series(real=outp_v)
                    ),
                    protocol_pb2.Named(
                        name="outn", values=protocol_pb2.Series(real=outn_v)
                    ),
                ],
                ground="vss",
            )
        ]
    )


class DecisionBracketTest(unittest.TestCase):
    def test_undecided_cycles_widen_the_reported_bracket(self) -> None:
        found = decision_bracket(
            [(-2e-3, -1), (-1e-3, -1), (0.0, 0), (0.5e-3, 0), (1e-3, 1), (2e-3, 1)]
        )
        self.assertEqual(found, offset_bracket(-1e-3, 1e-3, 2))
        self.assertEqual(value_in(found.midpoint, "V"), 0.0)
        self.assertEqual(value_in(found.half_width, "V"), 1e-3)

    def test_invalid_scans_do_not_produce_a_scalar_offset(self) -> None:
        cases = [
            ([], "no resolved"),
            ([(-1.0, 0), (1.0, 0)], "no resolved"),
            ([(-1.0, 1), (1.0, 1)], "no resolved"),
            ([(-1.0, -1), (0.0, 1), (1.0, -1)], "nonmonotonic"),
            ([(1.0, -1), (0.0, 1)], "strictly increasing"),
            ([(0.0, -1), (0.0, 1)], "strictly increasing"),
            ([(-1.0, -1), (float("nan"), 1)], "finite"),
            ([(-1.0, -1), (1.0, 2)], "invalid threshold decision"),
        ]
        for scan, message in cases:
            with self.subTest(scan=scan):
                with self.assertRaisesRegex(ValueError, message):
                    decision_bracket(scan)

    def test_edge_scans_refine_each_end_where_they_agree(self) -> None:
        """A fine bracket of 0 to 300 uV, 3 undecided cycles inside, and the
        scans about its ends, at 6.25 uV from a fine step below an end to
        one above: the last negative of the lower scan raises the lower
        end, the first positive of the upper scan lowers the upper end."""
        fine = offset_bracket(0.0, 300e-6, 3)
        lower = [(-25e-6, -1), (-12.5e-6, -1), (0.0, -1), (6.25e-6, -1), (12.5e-6, 0)]
        upper = [(281.25e-6, 0), (287.5e-6, 1), (300e-6, 1), (325e-6, 1)]
        self.assertEqual(
            refined_bracket(fine, lower, upper), offset_bracket(6.25e-6, 287.5e-6, 3)
        )
        undecided = [(0.0, 0), (6.25e-6, 0), (12.5e-6, 0)]
        self.assertEqual(refined_bracket(fine, undecided, undecided), fine)

    def test_contradicting_edge_scans_refine_nothing(self) -> None:
        """Of the bracket of 0 to 300 uV: a lower scan that decides positive
        at 6.25 uV and negative at 12.5 and 18.75 uV, out of order, keeps
        the lower end, as does one with a positive at or below it, and an
        upper scan with a negative at or above the upper end keeps that;
        where the two scans contradict each other, a negative of one at or
        above a positive of the other, both ends stay the fine scan's."""
        fine = offset_bracket(0.0, 300e-6, 3)
        agreeing_upper = [(287.5e-6, 0), (293.75e-6, 1)]
        narrow = offset_bracket(0.0, 25e-6, 0)
        cases = [
            (
                [(6.25e-6, 1), (12.5e-6, -1), (18.75e-6, -1)],
                agreeing_upper,
                fine,
                offset_bracket(0.0, 293.75e-6, 3),
            ),
            (
                [(-6.25e-6, 1), (6.25e-6, 1), (12.5e-6, 1)],
                agreeing_upper,
                fine,
                offset_bracket(0.0, 293.75e-6, 3),
            ),
            (
                [(0.0, -1), (6.25e-6, -1)],
                [(293.75e-6, 1), (306.25e-6, -1)],
                fine,
                offset_bracket(6.25e-6, 300e-6, 3),
            ),
            (
                [(0.0, -1), (6.25e-6, -1), (18.75e-6, -1)],
                [(12.5e-6, 1), (300e-6, 1)],
                fine,
                fine,
            ),
            (
                [(12.5e-6, -1), (18.75e-6, -1)],
                [(6.25e-6, 1), (12.5e-6, 1)],
                narrow,
                narrow,
            ),
        ]
        for lower, upper, bracket, expected in cases:
            with self.subTest(lower=lower, upper=upper):
                self.assertEqual(refined_bracket(bracket, lower, upper), expected)


class DecisionThresholdShowTest(unittest.TestCase):
    def test_show_through_program_matches_transients_and_extract(self) -> None:
        """Runs the full three-stage search and `show` through
        `decision_threshold_program` on real ngspice simulations covering:
        - adjacent ends with `upper` at the first point of the upper edge scan
          and unequal source DC voltages (`pos_dc=1.15 V, neg_dc=0.85 V`);
        - undecided cycles in both the fine scan and both edge scans;
        - transition at the last point of the lower edge scan on ground `gnd`
          with unequal source DC voltages (`pos_dc=0.9 V, neg_dc=1.3 V`).
        Verifies every plotted coordinate directly against the simulated
        transients (subtracting the sources' DC difference independently),
        exact marker alignment to drawn points, opening range, places, and
        caption. Note: because `comparator.stepped` drives ideal independent
        voltage sources that stay constant across `[k*T + T/4 + edge,
        (k+1)*T + T/4]`, a real ngspice fixture cannot vary `(v_pos - v_neg)`
        between the clock edge and evaluation end; the reading instant is
        held by `test_warmup_cycle_excluded_and_instant_and_dc_difference_held`
        via a synthetic transient whose input changes within each cycle."""
        cases = [
            (
                "adjacent_upper_first_unequal_dc",
                203.125e-6,
                400_000.0,
                "vss",
                1.15,
                0.85,
                200.0e-6,
                206.25e-6,
                0,
                "The fine scan had no undecided cycles inside the bracket.",
            ),
            (
                "undecided_between_ends",
                207.0e-6,
                20_000.0,
                "vss",
                _COMMON,
                _COMMON,
                156.25e-6,
                262.5e-6,
                4,
                "The fine scan had 4 undecided cycles inside the bracket.",
            ),
            (
                "lower_last_point_unequal_dc_gnd",
                221.0e-6,
                500_000.0,
                "gnd",
                0.9,
                1.3,
                218.75e-6,
                225.0e-6,
                0,
                "The fine scan had no undecided cycles inside the bracket.",
            ),
        ]
        parameters = _parameters()
        rising = [_T / 2 + k * _T for k in range(1 + _EDGE_POINTS)]
        for (
            name,
            offset,
            gain,
            ground_name,
            pos_dc,
            neg_dc,
            want_lower,
            want_upper,
            want_undecided,
            want_undecided_note,
        ) in cases:
            with self.subTest(case=name):
                testbench = _comparator_fixture(
                    offset,
                    gain,
                    ground_name=ground_name,
                    pos_dc=pos_dc,
                    neg_dc=neg_dc,
                )
                sim_results, found, figure = _run_staged_program(testbench, parameters)
                lower_v = value_in(found.lower, "V")
                upper_v = value_in(found.upper, "V")
                midpoint_v = value_in(found.midpoint, "V")
                half_width_v = value_in(found.half_width, "V")
                self.assertAlmostEqual(lower_v, want_lower, delta=1e-12)
                self.assertAlmostEqual(upper_v, want_upper, delta=1e-12)
                self.assertEqual(found.undecided, want_undecided)

                self.assertFalse(figure.shared_x)
                self.assertEqual(len(figure.panels), 1)
                (panel,) = figure.panels
                self.assertEqual(
                    (panel.x.label, panel.x.unit, panel.y.label, panel.y.unit),
                    (
                        "sources' input difference",
                        "V",
                        "output difference",
                        "V",
                    ),
                )
                self.assertEqual(
                    [(c.name, c.kind) for c in panel.curves],
                    [
                        ("lower scan", CurveKind.POINTS),
                        ("upper scan", CurveKind.POINTS),
                        ("bracket", CurveKind.CURVE_KIND_UNSPECIFIED),
                    ],
                )
                lower_c, upper_c, bracket_c = panel.curves

                # Compare every point of both edge scans directly against the
                # two final-stage transients (discarding cycle 0, the warm-up,
                # and subtracting the sources' DC difference independently).
                parsed = results_of(sim_results, preparation_pb2.WorkflowState())
                self.assertEqual(len(parsed.sessions), 2)
                all_expected_x: list[float] = []
                dc_diff = pos_dc - neg_dc
                for scan_curve, (tran,) in zip(
                    (lower_c, upper_c), parsed.sessions, strict=True
                ):
                    self.assertEqual(len(scan_curve.x), _EDGE_POINTS)
                    self.assertEqual(len(scan_curve.y), _EDGE_POINTS)
                    inputs = np.real(tran.v("inp")) - np.real(tran.v("inn")) - dc_diff
                    outputs = np.real(tran.v("outp")) - np.real(tran.v("outn"))
                    expected_x = [
                        analysis.value_at(tran.x, inputs, start) for start in rising[1:]
                    ]
                    expected_y = [
                        analysis.value_at(tran.x, outputs, start + _WIDTH)
                        for start in rising[1:]
                    ]
                    # Every simulated point has a distinct real output, so
                    # replacing coordinates with constants would fail.
                    self.assertEqual(
                        len(set(round(y, 6) for y in expected_y)), _EDGE_POINTS
                    )
                    for k in range(_EDGE_POINTS):
                        self.assertAlmostEqual(
                            scan_curve.x[k], expected_x[k], delta=1e-12
                        )
                        self.assertAlmostEqual(
                            scan_curve.y[k], expected_y[k], delta=1e-12
                        )
                    all_expected_x.extend(expected_x)

                # Undecided case has real plotted points strictly between ±V/2.
                if name == "undecided_between_ends":
                    lower_undecided = [y for y in lower_c.y if abs(y) < _V / 2]
                    upper_undecided = [y for y in upper_c.y if abs(y) < _V / 2]
                    self.assertEqual(len(lower_undecided), 2)
                    self.assertEqual(len(upper_undecided), 1)
                else:
                    self.assertTrue(all(abs(y) >= _V / 2 for y in lower_c.y))
                    self.assertTrue(all(abs(y) >= _V / 2 for y in upper_c.y))

                # Bracket curve joins lower and upper at y = 0.
                self.assertEqual(list(bracket_c.x), [lower_v, upper_v])
                self.assertEqual(list(bracket_c.y), [0.0, 0.0])

                # Places: only lower and upper on x (midpoint has no marker).
                self.assertEqual(
                    [(f.field, f.panel, f.axis) for f in figure.fields],
                    [
                        ("lower", 0, Side.X),
                        ("upper", 0, Side.X),
                    ],
                )

                # Markers match extract and take the exact sample coordinates.
                by_field = {m.field: m for m in panel.markers}
                self.assertEqual(set(by_field), {"lower", "upper", "half_width"})

                low_mk = by_field["lower"]
                low_idx = min(
                    range(_EDGE_POINTS), key=lambda i: abs(lower_c.x[i] - lower_v)
                )
                self.assertEqual(low_mk.x, lower_c.x[low_idx])
                self.assertEqual(low_mk.y, lower_c.y[low_idx])
                self.assertAlmostEqual(low_mk.x, lower_v, delta=1e-12)
                self.assertLessEqual(low_mk.y, -_V / 2)

                high_mk = by_field["upper"]
                high_idx = min(
                    range(_EDGE_POINTS), key=lambda i: abs(upper_c.x[i] - upper_v)
                )
                self.assertEqual(high_mk.x, upper_c.x[high_idx])
                self.assertEqual(high_mk.y, upper_c.y[high_idx])
                self.assertAlmostEqual(high_mk.x, upper_v, delta=1e-12)
                self.assertGreaterEqual(high_mk.y, _V / 2)

                if name == "adjacent_upper_first_unequal_dc":
                    self.assertEqual(high_idx, 0)
                if name == "lower_last_point_unequal_dc_gnd":
                    self.assertEqual(low_idx, _EDGE_POINTS - 1)

                # References: ±half supply and unlabelled vertical lines at
                # lower and upper.
                self.assertEqual(
                    [(r.axis, r.label) for r in panel.references],
                    [
                        (Side.Y, "+half supply"),
                        (Side.Y, "−half supply"),
                        (Side.X, ""),
                        (Side.X, ""),
                    ],
                )
                self.assertAlmostEqual(panel.references[0].value, _V / 2, delta=1e-15)
                self.assertAlmostEqual(panel.references[1].value, -_V / 2, delta=1e-15)
                self.assertEqual(panel.references[2].value, low_mk.x)
                self.assertEqual(panel.references[3].value, high_mk.x)

                hw_mk = by_field["half_width"]
                self.assertAlmostEqual(hw_mk.x, midpoint_v, delta=1e-15)
                self.assertEqual(hw_mk.y, 0.0)
                self.assertTrue(hw_mk.HasField("value"))
                self.assertAlmostEqual(hw_mk.value, half_width_v, delta=1e-15)
                self.assertEqual(hw_mk.unit, "V")
                self.assertAlmostEqual(
                    hw_mk.x, (bracket_c.x[0] + bracket_c.x[1]) / 2, delta=1e-15
                )

                # Opening range frames both edge scans with 10 % margin and
                # strictly contains every placed marker.
                expected_open = figure_lib.open_around(
                    [*all_expected_x, lower_v, upper_v], margin=0.1
                )
                self.assertTrue(panel.HasField("open_x"))
                self.assertAlmostEqual(panel.open_x.low, expected_open.low, delta=1e-15)
                self.assertAlmostEqual(
                    panel.open_x.high, expected_open.high, delta=1e-15
                )
                for placed_x in (low_mk.x, high_mk.x):
                    self.assertLess(panel.open_x.low, placed_x)
                    self.assertLess(placed_x, panel.open_x.high)

                # Caption states final-stage scans, discarded warm-up, and the
                # call's fine-scan undecided count, with no missing-cycle or
                # unexpected-decision notes.
                self.assertIn("Final-stage scans", figure.caption)
                self.assertIn("warm-up cycles discarded", figure.caption)
                self.assertIn(want_undecided_note, figure.caption)
                self.assertNotIn("No cycle of the final scans", figure.caption)
                self.assertNotIn("In this call", figure.caption)

    def test_warmup_cycle_excluded_and_instant_and_dc_difference_held(self) -> None:
        """Runs stage 3 (`advance`, `extract`, `show`) on synthetic transients
        with unequal source DC levels (`pos_dc=1.15 V, neg_dc=0.85 V`), a
        `+1 mV` shift of `v(inp) - v(inn)` between each cycle's clock rising
        edge and evaluation end, and extreme bogus warm-up cycles (`-1.0 V,
        99.0 V` and `1.0 V, -99.0 V`). Verifies that warm-up cycles are
        excluded, x is read at the clock rising edge (not evaluation end) with
        the sources' DC difference subtracted, y is read at evaluation end (not
        the rising edge), markers sit on the exact drawn sample points, and
        singular `1 undecided cycle` wording is used."""
        pos_dc, neg_dc = 1.15, 0.85
        testbench = _comparator_fixture(0.0, 1.0, pos_dc=pos_dc, neg_dc=neg_dc)
        parameters = _parameters()
        fine = offset_bracket(0.0, 50e-6, 1)
        lower_inputs, upper_inputs = edge_scans(fine)
        lower_outputs = [-1.8, -1.7, -1.6, -1.5, -1.4, 0.2, 0.4, 0.6]
        upper_outputs = [-0.5, -0.3, -0.1, 1.4, 1.5, 1.6, 1.7, 1.8]
        sim_results = [
            _synthetic_transient(
                [-1.0, *lower_inputs],
                [99.0, *lower_outputs],
                pos_dc=pos_dc,
                neg_dc=neg_dc,
                eval_input_shift=1e-3,
            ),
            _synthetic_transient(
                [1.0, *upper_inputs],
                [-99.0, *upper_outputs],
                pos_dc=pos_dc,
                neg_dc=neg_dc,
                eval_input_shift=1e-3,
            ),
        ]
        found, figure = _run_stage3_through_advance(
            testbench, parameters, fine, sim_results
        )
        self.assertEqual(found, fine)
        (panel,) = figure.panels
        lower_c, upper_c, _ = panel.curves
        self.assertEqual(len(lower_c.x), _EDGE_POINTS)
        self.assertEqual(len(upper_c.x), _EDGE_POINTS)
        # Coordinates match the rising-edge inputs (not eval_end's +1 mV shift
        # and not shifted by pos_dc - neg_dc = 0.30 V) and eval-end outputs.
        for k in range(_EDGE_POINTS):
            self.assertAlmostEqual(lower_c.x[k], lower_inputs[k], delta=1e-12)
            self.assertAlmostEqual(lower_c.y[k], lower_outputs[k], delta=1e-12)
            self.assertAlmostEqual(upper_c.x[k], upper_inputs[k], delta=1e-12)
            self.assertAlmostEqual(upper_c.y[k], upper_outputs[k], delta=1e-12)
        # Warm-up cycles (-1.0 V, 99.0 V) and (1.0 V, -99.0 V) are excluded.
        self.assertGreater(panel.open_x.low, -1e-3)
        self.assertLess(panel.open_x.high, 1e-3)
        by_field = {m.field: m for m in panel.markers}
        self.assertEqual(by_field["lower"].x, lower_c.x[4])
        self.assertEqual(by_field["lower"].y, lower_c.y[4])
        self.assertEqual(by_field["upper"].x, upper_c.x[3])
        self.assertEqual(by_field["upper"].y, upper_c.y[3])
        self.assertIn(
            "The fine scan had 1 undecided cycle inside the bracket.", figure.caption
        )
        self.assertNotIn("No cycle of the final scans", figure.caption)
        self.assertNotIn("In this call", figure.caption)

    def test_bound_marker_uses_sample_coordinates_and_falls_back_to_bracket_line(
        self,
    ) -> None:
        """Where a final-scan sample matches a bound within `figure.check`'s
        tolerance (`1e-9` rel, `1e-15` abs), the bound's marker takes that
        sample's own `(x, y)` coordinates (both of them, e.g. `x = 0.0` for
        result `lower = 2.168e-19 V`). Where no sample matches within that
        tolerance, the marker stands on the drawn `bracket` line at `(bound,
        0.0)` — never on a half-supply line — and the caption states in one
        sentence that no cycle of the final scans stands at that bound."""
        testbench = _comparator_fixture(0.0, 1.0)
        parameters = _parameters()
        fine = offset_bracket(0.0, 50e-6, 0)
        base_lower_xs, base_upper_xs = edge_scans(fine)
        lower_ys = [-1.8, -1.7, -1.6, -1.5, -1.4, 0.2, 0.4, 0.6]
        upper_ys = [-0.5, -0.3, -0.1, 1.4, 1.5, 1.6, 1.7, 1.8]

        def call_show(
            lower_v: float,
            upper_v: float,
            lower_xs: list[float],
            upper_xs: list[float],
        ) -> Figure:
            sim_results = [
                _synthetic_transient([lower_xs[-1], *lower_xs], [0.0, *lower_ys]),
                _synthetic_transient([upper_xs[-1], *upper_xs], [0.0, *upper_ys]),
            ]
            done_state = state_proto(
                DecisionThresholdState(lower=lower_v, upper=upper_v, undecided=0)
            )
            ext_resp = _call_program(
                testbench,
                protocol_pb2.Request(
                    id="extract",
                    parameters=pack(parameters),
                    fixture="fixture",
                    extract=protocol_pb2.Extract(state=done_state, results=sim_results),
                ),
            )
            self.assertEqual(ext_resp.WhichOneof("outcome"), "result", ext_resp)
            show_resp = _call_program(
                testbench,
                protocol_pb2.Request(
                    id="show",
                    parameters=pack(parameters),
                    fixture="fixture",
                    show=protocol_pb2.Show(
                        state=done_state, results=sim_results, result=ext_resp.result
                    ),
                ),
            )
            self.assertEqual(show_resp.WhichOneof("outcome"), "figure", show_resp)
            return show_resp.figure

        # 1. Sample x = 0.0 matches result lower = 2.168e-19 V within abs_tol:
        # marker takes BOTH coordinates of the sample (x = 0.0, not 2.168e-19).
        with self.subTest("sample_within_tolerance_takes_sample_coords"):
            fig = call_show(2.168404344971009e-19, 50e-6, base_lower_xs, base_upper_xs)
            panel = fig.panels[0]
            lower_c, upper_c, _ = panel.curves
            by_field = {m.field: m for m in panel.markers}
            self.assertEqual(lower_c.x[4], 0.0)
            self.assertEqual(by_field["lower"].x, lower_c.x[4])
            self.assertEqual(by_field["lower"].y, lower_c.y[4])
            self.assertEqual(by_field["upper"].x, upper_c.x[3])
            self.assertEqual(by_field["upper"].y, upper_c.y[3])
            self.assertNotIn("No cycle of the final scans", fig.caption)

        # 2. Sample shifted by 1e-7 V (outside figure.check tolerance, inside
        # half an edge step): lower marker stands on bracket at y = 0.0.
        with self.subTest("lower_outside_tolerance_falls_back_to_bracket"):
            shifted_lower = [x + 1e-7 for x in base_lower_xs]
            fig = call_show(0.0, 50e-6, shifted_lower, base_upper_xs)
            panel = fig.panels[0]
            _, upper_c, bracket_c = panel.curves
            by_field = {m.field: m for m in panel.markers}
            self.assertEqual(by_field["lower"].x, bracket_c.x[0])
            self.assertEqual(by_field["lower"].y, 0.0)
            self.assertEqual(by_field["upper"].x, upper_c.x[3])
            self.assertEqual(by_field["upper"].y, upper_c.y[3])
            self.assertIn("No cycle of the final scans stands at lower.", fig.caption)
            self.assertNotIn("or upper", fig.caption)

        # 3. Only upper misses (shifted by 100 uV, far beyond half an edge
        # step): upper marker stands on bracket at y = 0.0, not +half supply.
        with self.subTest("upper_missing_falls_back_to_bracket"):
            shifted_upper = [x + 100e-6 for x in base_upper_xs]
            fig = call_show(0.0, 50e-6, base_lower_xs, shifted_upper)
            panel = fig.panels[0]
            lower_c, _, bracket_c = panel.curves
            by_field = {m.field: m for m in panel.markers}
            self.assertEqual(by_field["lower"].x, lower_c.x[4])
            self.assertEqual(by_field["lower"].y, lower_c.y[4])
            self.assertEqual(by_field["upper"].x, bracket_c.x[1])
            self.assertEqual(by_field["upper"].y, 0.0)
            self.assertIn("No cycle of the final scans stands at upper.", fig.caption)

        # 4. Both bounds have no matching cycle (shifted by 100 uV): both
        # markers stand on bracket at y = 0.0, never at ±half supply.
        with self.subTest("both_missing_fall_back_to_bracket"):
            shifted_lower = [x - 100e-6 for x in base_lower_xs]
            shifted_upper = [x + 100e-6 for x in base_upper_xs]
            fig = call_show(0.0, 50e-6, shifted_lower, shifted_upper)
            panel = fig.panels[0]
            _, _, bracket_c = panel.curves
            by_field = {m.field: m for m in panel.markers}
            self.assertEqual(by_field["lower"].x, bracket_c.x[0])
            self.assertEqual(by_field["lower"].y, 0.0)
            self.assertEqual(by_field["upper"].x, bracket_c.x[1])
            self.assertEqual(by_field["upper"].y, 0.0)
            self.assertIn(
                "No cycle of the final scans stands at lower or upper.", fig.caption
            )

        # 5. Real ngspice run at a large common mode (1e6 V) where float64
        # cancellation shifts the sampled x beyond figure.check's tolerance:
        # markers stand on the bracket line at 0 V, never at ±half supply.
        with self.subTest("large_common_mode_ngspice_falls_back_to_bracket"):
            large_cm = _comparator_fixture(
                203.125e-6, 400_000.0, pos_dc=1e6, neg_dc=1e6
            )
            _, found_cm, fig_cm = _run_staged_program(large_cm, parameters)
            panel_cm = fig_cm.panels[0]
            by_field_cm = {m.field: m for m in panel_cm.markers}
            self.assertAlmostEqual(
                by_field_cm["lower"].x, value_in(found_cm.lower, "V"), delta=1e-15
            )
            self.assertEqual(by_field_cm["lower"].y, 0.0)
            self.assertAlmostEqual(
                by_field_cm["upper"].x, value_in(found_cm.upper, "V"), delta=1e-15
            )
            self.assertEqual(by_field_cm["upper"].y, 0.0)
            self.assertIn(
                "No cycle of the final scans stands at lower or upper.",
                fig_cm.caption,
            )

    def test_caption_reports_observed_final_scan_decisions_through_advance(
        self,
    ) -> None:
        """Runs stage 3 through `advance`, `extract` and `show` for cases where
        final-scan cycles at a bound do not decide the expected sign (including
        conflicting overlapping scans and opposite-sign cycles at both ends),
        verifying that the caption states only what is observed at each bound
        without inventing causal reasons."""
        testbench = _comparator_fixture(0.0, 1.0)
        parameters = _parameters()
        cases = [
            (
                # Conflicting scans at [6.25, 12.5, 18.75] uV keep fine [0, 25]
                # uV; lower scan is undecided at 0 uV while upper scan decides
                # positive at 25 uV.
                "conflicting_scans_undecided_at_lower",
                offset_bracket(0.0, 25e-6, 0),
                [-1.8, -1.7, -1.6, -1.5, 0.2, -1.4, -1.5, -1.6],
                [1.3, 1.4, 1.5, 1.6, 1.7, 1.8, 1.85, 1.9],
                0.2,
                1.6,
                "In this call, the final scan's cycle at lower is undecided.",
            ),
            (
                # Both scans read - - - - + + + + around [0, 50] uV, so lower
                # decides positive at 0 uV and upper decides negative at 50 uV.
                "both_bounds_opposite_sign",
                offset_bracket(0.0, 50e-6, 1),
                [-1.8, -1.7, -1.6, -1.5, 1.4, 1.5, 1.6, 1.7],
                [-1.7, -1.6, -1.5, -1.4, 1.5, 1.6, 1.7, 1.8],
                1.4,
                -1.4,
                "In this call, the final scan's cycle at lower decides "
                "positive and the cycle at upper decides negative.",
            ),
            (
                # Only lower disagrees (decides positive at 0 uV).
                "only_lower_decides_positive",
                offset_bracket(0.0, 50e-6, 1),
                [-1.8, -1.7, -1.6, -1.5, 1.4, 1.5, 1.6, 1.7],
                [-0.5, -0.3, -0.1, 1.4, 1.5, 1.6, 1.7, 1.8],
                1.4,
                1.4,
                "In this call, the final scan's cycle at lower decides positive.",
            ),
            (
                # Only upper disagrees (decides negative at 50 uV).
                "only_upper_decides_negative",
                offset_bracket(0.0, 50e-6, 1),
                [-1.8, -1.7, -1.6, -1.5, -1.4, 0.2, 0.4, 0.6],
                [-1.7, -1.6, -1.5, -1.4, 1.5, 1.6, 1.7, 1.8],
                -1.4,
                -1.4,
                "In this call, the final scan's cycle at upper decides negative.",
            ),
        ]
        for (
            name,
            fine,
            lower_outputs,
            upper_outputs,
            want_lower_y,
            want_upper_y,
            want_observation,
        ) in cases:
            with self.subTest(case=name):
                lower_inputs, upper_inputs = edge_scans(fine)
                sim_results = [
                    _synthetic_transient(
                        [lower_inputs[-1], *lower_inputs], [0.0, *lower_outputs]
                    ),
                    _synthetic_transient(
                        [upper_inputs[-1], *upper_inputs], [0.0, *upper_outputs]
                    ),
                ]
                found, figure = _run_stage3_through_advance(
                    testbench, parameters, fine, sim_results
                )
                self.assertEqual(found, fine)
                panel = figure.panels[0]
                lower_c, upper_c, _ = panel.curves
                by_field = {m.field: m for m in panel.markers}
                self.assertEqual(by_field["lower"].x, lower_c.x[4])
                self.assertAlmostEqual(by_field["lower"].y, want_lower_y, delta=1e-12)
                self.assertEqual(by_field["upper"].x, upper_c.x[3])
                self.assertAlmostEqual(by_field["upper"].y, want_upper_y, delta=1e-12)
                # The call's own sentences are exactly the one expected.
                observed = [
                    sentence.rstrip(".")
                    for sentence in figure.caption.split(". ")
                    if sentence.startswith(("In this call", "No cycle"))
                ]
                self.assertEqual(observed, [want_observation.rstrip(".")])
                self.assertNotIn("because", figure.caption)
                self.assertNotIn("kept from the fine scan", figure.caption)

    def test_scan_with_no_transition_errors_in_advance(self) -> None:
        """When the comparator's threshold lies outside the ±10 mV coarse scan
        (every cycle decides negative), stage 1's advance returns an error, so
        neither extraction nor `show` runs."""
        (condition,) = nominal.resolve(_PDK)
        testbench = _comparator_fixture(offset=20e-3, gain=400_000.0)
        parameters = _parameters()
        plan_resp = _call_program(
            testbench,
            protocol_pb2.Request(
                id="plan",
                parameters=pack(parameters),
                fixture="fixture",
                plan=protocol_pb2.Plan(),
            ),
            condition=condition,
        )
        self.assertEqual(plan_resp.WhichOneof("outcome"), "planned", plan_resp)
        sim_results = _simulate(plan_resp.planned, fixture_proto(testbench))
        adv_resp = _call_program(
            testbench,
            protocol_pb2.Request(
                id="advance 1",
                parameters=pack(parameters),
                fixture="fixture",
                advance=protocol_pb2.Advance(
                    state=plan_resp.planned.state,
                    results=sim_results,
                    stage=1,
                ),
            ),
            condition=condition,
        )
        self.assertEqual(adv_resp.WhichOneof("outcome"), "error", adv_resp)
        self.assertRegex(adv_resp.error, "no resolved negative-to-positive transition")

    def test_every_result_quantity_is_placed_or_listed_with_why(self) -> None:
        """Every Quantity field of DecisionThresholdResult is placed on an axis
        except `_UNPLACED_QUANTITIES` (`half_width` marked with its value, and
        `midpoint` which has no marker of its own); `undecided` is a count (not
        a Quantity), stated in the caption."""
        testbench = _comparator_fixture(offset=203.125e-6, gain=400_000.0)
        _, found, figure = _run_staged_program(testbench, _parameters())
        descriptor = found.DESCRIPTOR
        assert descriptor is not None
        quantities = {
            f.name
            for f in descriptor.fields
            if f.message_type is not None
            and f.message_type.full_name == "ledare.Quantity"
        }
        placed = {f.field for f in figure.fields}
        self.assertEqual(placed, {"lower", "upper"})
        self.assertEqual(quantities - placed, set(_UNPLACED_QUANTITIES))
        valued = {
            m.field for p in figure.panels for m in p.markers if m.HasField("value")
        }
        self.assertEqual(valued, {"half_width"})
        # `undecided` is not a Quantity; verify it is not missed or misclassified.
        self.assertNotIn("undecided", quantities)
        self.assertTrue(math.isfinite(figure.panels[0].open_x.low))


if __name__ == "__main__":
    unittest.main()
