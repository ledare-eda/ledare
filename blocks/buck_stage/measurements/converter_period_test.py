# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""ConverterPeriod (converter_period.py), run as its program, on converters
of its own whose figures their circuits give: an ideal stage, a source that
drives lx from ground to `_V` and back as the high side's gate is low, its
edges a hundredth of `_T`, into `_L`, `_C` and the load `_R`, which draws
`_I` at the output, half the supply; the gates, capacitors of `_CG` that
their sources charge; and the supply, which draws `_V` / `_RV` of its own.

Periodic, the inductor carries `_I` on average and swings `(_V / 2) (_T / 2)
/ _L` about it, so that its least current is `_I` less half that; lx
neither falls below ground nor rises above the supply; and the period
loses the supply's `_V^2 / _RV` over `_T`, and each driver's `_CG _V^2`,
less what lx passes on, `_V _I _T / 2`, as its current's ripple is
symmetric about its average while lx is high.
"""

from __future__ import annotations

import math
import os
import unittest

import numpy as np

from blocks.buck_stage.measurements.converter_period_pb2 import (
    ConverterPeriodParameters,
    ConverterPeriodResult,
)
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.sim import kernel
from ledare.sim.simulator import _ngspice
from ledare.spec.conditions import Condition, nominal
from ledare.spec.measurements import analysis, protocol_pb2
from ledare.spec.measurements.figure_pb2 import CurveKind, Figure, Side
from ledare.spec.measurements.framework.compile_rust import compile_responses
from ledare.spec.measurements.framework.decode import fixture_view, simulation_result
from ledare.spec.measurements.framework.protocol import (
    condition_proto,
    fixture_proto,
)
from ledare.spec.measurements.harness import program, run
from ledare.spec.measurements.measurement_type import Result, Simulation, Tran
from ledare.spec.measurements.protocol import (
    pack,
    results_of,
    simulation_proto,
    unpack,
)
from ledare.spec.measurements.roles_pb2 import Net, Source
from ledare.spec.preparation_pb2 import WorkflowState

_PDK = pdk_lib.load("gf180mcuD")
_PROGRAM = os.environ["MEASUREMENT_PROGRAM_RLOCATION"]

_V = 2.0
_T = 1e-6
_EDGE = 0.01 * _T
_DEAD = 20e-9
_L = 100e-6
_C = 2e-9
_I = 10e-3
_R = (_V / 2) / _I
_RV = 100.0
_CG = 1e-9

# The gates' edges, as the buck stage's bench times them: the high side's
# gate falls a dead time into the period, its stage on for half of it, and
# the low side's rises a dead time after the high side's rises.
_HIGH = 0.5 * _T
_LOW = _T - _HIGH - 2 * _EDGE - 2 * _DEAD
_HIGH_FALLS = _DEAD
_HIGH_RISES = _HIGH_FALLS + _HIGH
_LOW_RISES = _HIGH_RISES + _EDGE + _DEAD
_LOW_FALLS = _LOW_RISES + _LOW

# Singular Quantity fields of ConverterPeriodResult that `show` leaves
# unplaced, with why each is not a position on an axis of the figure.
_UNPLACED: dict[str, str] = {
    "rise_above_supply": (
        "relative to the supply rail rather than a position on the 0-referenced "
        "lx axis; marked with its explicit value on lx because no spec line "
        "judges it"
    ),
    "inductor_drift": (
        "dimensionless fractional change between consecutive periods' averages, "
        "not a position on the current axis; omitted as a marker on the current "
        "panel so it does not collide with the average and minimum labels "
        "between the current limits"
    ),
}


def _pulse(
    initial: float, pulsed: float, delay: float, width: float
) -> parts.IdealPart:
    return parts.vsource(
        initial,
        transient=parts.pulse(
            initial,
            pulsed,
            delay_s=delay,
            rise_s=_EDGE,
            fall_s=_EDGE,
            width_s=width - _EDGE,
            period_s=_T,
        ),
    )


def _converter(
    *,
    lx_low: float = 0.0,
    lx_high: float = _V,
    load_r: float = _R,
) -> Block:
    """The ideal converter, with configurable lx rails and load resistance."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VDD", parts.vsource(_V), p="vdd", n="gnd")
    netlist.add("RV", parts.resistor(_RV), a="vdd", b="gnd")
    netlist.add("VPG", _pulse(_V, 0.0, _HIGH_FALLS, _HIGH), p="pg", n="gnd")
    netlist.add("CPG", parts.capacitor(_CG), a="pg", b="gnd")
    netlist.add("VNG", _pulse(0.0, _V, _LOW_RISES, _LOW), p="ng", n="gnd")
    netlist.add("CNG", parts.capacitor(_CG), a="ng", b="gnd")
    netlist.add("VLX", _pulse(lx_low, lx_high, _HIGH_FALLS, _HIGH), p="lx", n="gnd")
    netlist.add("VL", parts.vsource(0.0), p="lx", n="lxl")
    netlist.add("L", parts.inductor(_L), a="lxl", b="out")
    netlist.add("C", parts.capacitor(_C), a="out", b="gnd")
    netlist.add("R", parts.resistor(load_r), a="out", b="gnd")
    return netlist.build("converter", [ground("gnd")])


def _parameters(*, periods: int = 12) -> ConverterPeriodParameters:
    def seconds(value: float) -> Quantity:
        return Quantity(value=value, unit="s")

    return ConverterPeriodParameters(
        supply=Source(name="VDD"),
        high_gate=Source(name="VPG"),
        low_gate=Source(name="VNG"),
        meter=Source(name="VL"),
        lx=Net(name="lx"),
        supply_voltage=Quantity(value=_V, unit="V"),
        period=seconds(_T),
        periods=periods,
        step=seconds(_EDGE),
        max_step=seconds(_EDGE),
        high_gate_falls=seconds(_HIGH_FALLS),
        high_gate_rises=seconds(_HIGH_RISES),
        low_gate_rises=seconds(_LOW_RISES),
        low_gate_falls=seconds(_LOW_FALLS),
    )


def _call(
    request: protocol_pb2.Request,
    testbench: Block | None = None,
    *,
    condition: Condition | None = None,
) -> protocol_pb2.Response:
    """The program's response to `request`, on `testbench` (default: the ideal
    converter), compiling `plan` and `advance` responses through the deck
    compiler."""
    bench = _converter() if testbench is None else testbench
    fixture = fixture_proto(bench)
    requests = protocol_pb2.Requests(
        views={"converter": fixture_view(fixture, _PDK.descriptor)},
        requests=[request],
    )
    responses = run(program(_PROGRAM), requests)
    if request.WhichOneof("call") in ("plan", "advance"):
        assert condition is not None
        compile_inputs = protocol_pb2.CompileInputs(
            pdk=_PDK.descriptor,
            fixtures={"converter": fixture},
            calls=[
                protocol_pb2.CompileCall(
                    id=request.id,
                    fixture="converter",
                    condition=condition_proto(condition),
                )
            ],
        )
        responses = compile_responses(compile_inputs, responses)
    (response,) = responses.responses
    return response


def _planned(
    parameters: ConverterPeriodParameters, testbench: Block | None = None
) -> protocol_pb2.Response:
    (condition,) = nominal.resolve(_PDK)
    return _call(
        protocol_pb2.Request(
            id="plan",
            parameters=pack(parameters),
            fixture="converter",
            plan=protocol_pb2.Plan(),
        ),
        testbench=testbench,
        condition=condition,
    )


def _simulate_planned(
    planned: protocol_pb2.Planned,
    testbench: Block,
) -> list[protocol_pb2.SimulationResult]:
    ngspice, environment = _ngspice()
    fixture = fixture_proto(testbench)
    return [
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
        for simulation in planned.simulations
    ]


def _run_program(
    parameters: ConverterPeriodParameters, testbench: Block | None = None
) -> tuple[ConverterPeriodResult, Figure, Result]:
    """Plans, simulates, extracts and shows `parameters` on `testbench`
    through `converter_period_program`, also returning the transient `Result`."""
    bench = _converter() if testbench is None else testbench
    planned = _planned(parameters, testbench=bench)
    assert planned.WhichOneof("outcome") == "planned", planned
    results = _simulate_planned(planned.planned, bench)
    extracted = _call(
        protocol_pb2.Request(
            id="extract",
            parameters=pack(parameters),
            fixture="converter",
            extract=protocol_pb2.Extract(results=results),
        ),
        testbench=bench,
    )
    assert extracted.WhichOneof("outcome") == "result", extracted
    shown = _call(
        protocol_pb2.Request(
            id="show",
            parameters=pack(parameters),
            fixture="converter",
            show=protocol_pb2.Show(results=results, result=extracted.result),
        ),
        testbench=bench,
    )
    assert shown.WhichOneof("outcome") == "figure", shown
    tran = results_of(results, WorkflowState()).sessions[0][0]
    return unpack(extracted.result, ConverterPeriodResult), shown.figure, tran


def _measured() -> ConverterPeriodResult:
    """The program planning its transient, the solver simulating it and the
    program extracting the result from its."""
    found, _, _ = _run_program(_parameters())
    return found


def _expected_period_min_neg(
    tran: Result, periods: int, period: float
) -> tuple[list[float], list[float]]:
    """Expected `(t, -min(lx))` for each period `0..periods-1`, derived from
    the saved `lx` samples in `[k * period, (k + 1) * period]`."""
    t = np.asarray(tran.x, dtype=float)
    lx = np.real(tran.v("lx")).astype(float)
    xs: list[float] = []
    ys: list[float] = []
    for k in range(periods):
        mask = (t >= k * period) & (t <= (k + 1) * period)
        t_k = t[mask]
        lx_k = lx[mask]
        idx = int(np.argmin(lx_k))
        xs.append(float(t_k[idx]))
        ys.append(-float(lx_k[idx]))
    return xs, ys


def _expected_running_energy_at(
    tran: Result, start: float, t_end: float, supply: float
) -> float:
    """Independent integral of the fixture's currents over `[start, t_end]`
    using `analysis.integral` directly."""
    x = np.asarray(tran.x, dtype=float)
    lx = np.real(tran.v("lx")).astype(float)
    supplied = -np.real(tran.i("VDD")).astype(float)
    inductor = np.real(tran.i("VL")).astype(float)
    high = -np.real(tran.i("VPG")).astype(float)
    low = -np.real(tran.i("VNG")).astype(float)
    given = supply * analysis.integral(x, supplied, start, t_end)
    passed_on = analysis.integral(x, lx * inductor, start, t_end)
    hf_end = min(t_end, start + _HIGH_FALLS)
    d_high_1 = analysis.integral(x, high, start, hf_end) if hf_end > start else 0.0
    hr_start = start + _HIGH_RISES
    d_high_2 = analysis.integral(x, high, hr_start, t_end) if t_end > hr_start else 0.0
    lr_start = start + _LOW_RISES
    lf_end = min(t_end, start + _LOW_FALLS)
    d_low = analysis.integral(x, low, lr_start, lf_end) if lf_end > lr_start else 0.0
    return given + supply * (d_high_1 + d_high_2 + d_low) - passed_on


class ConverterPeriodTest(unittest.TestCase):
    def test_the_last_period_of_an_ideal_converter(self) -> None:
        found = _measured()
        self.assertAlmostEqual(value_in(found.undershoot, "V"), 0.0, places=9)
        self.assertAlmostEqual(value_in(found.rise_above_supply, "V"), 0.0, places=9)
        self.assertAlmostEqual(
            value_in(found.inductor_current, "A") / _I, 1.0, delta=1e-3
        )
        ripple = (_V / 2) * (_T / 2) / _L
        self.assertAlmostEqual(
            value_in(found.inductor_minimum, "A") / (_I - ripple / 2), 1.0, delta=0.03
        )
        self.assertLess(value_in(found.inductor_drift, "1"), 1e-4)
        self.assertEqual(found.energy.unit, "J")
        energy = _V**2 / _RV * _T + 2 * _CG * _V**2 - _V * _I * _T / 2
        self.assertAlmostEqual(value_in(found.energy, "J") / energy, 1.0, delta=0.01)

    def test_a_period_without_one_before_it_or_of_edges_out_of_order_is_refused(
        self,
    ) -> None:
        refused = _planned(_parameters(periods=1))
        self.assertIn("read beside the one before it", refused.error)
        reversed_gates = _parameters()
        reversed_gates.low_gate_falls.CopyFrom(Quantity(value=_LOW_RISES / 2, unit="s"))
        self.assertIn("gates' edges at", _planned(reversed_gates).error)

    def test_show_matches_extract_curves_markers_and_running_energy(self) -> None:
        """On the nominal converter (zero undershoot): all five panels, curves
        equal to what `extract` read, markers on their curves, interior running
        energy points agreeing with the fixture's currents, and unplaced fields
        listed with why."""
        params = _parameters(periods=12)
        found, shown, tran = _run_program(params)
        start = 11 * _T
        stop = 12 * _T

        self.assertTrue(shown.shared_x)
        self.assertTrue(shown.HasField("open_x"))
        self.assertTrue(
            math.isclose(shown.open_x.low, start - 0.1 * _T, rel_tol=1e-12),
            f"open_x.low={shown.open_x.low}, expected {start - 0.1 * _T}",
        )
        self.assertEqual(shown.open_x.high, stop)
        self.assertEqual(
            [(p.y.label, p.y.unit) for p in shown.panels],
            [
                ("lx", "V"),
                ("lx below vss", "V"),
                ("gate drive", "V"),
                ("inductor current", "A"),
                ("energy lost", "J"),
            ],
        )
        for panel in shown.panels:
            self.assertEqual(
                (panel.x.label, panel.x.unit, panel.x.log), ("time", "s", False)
            )
            self.assertFalse(panel.y.log)
            self.assertFalse(panel.HasField("open_x"))
            self.assertFalse(panel.HasField("open_y"))

        lx_panel, under_panel, gate_panel, ind_panel, en_panel = shown.panels
        t = np.asarray(tran.x, dtype=float)
        lx = np.real(tran.v("lx")).astype(float)
        pg = np.real(tran.v("pg")).astype(float)
        ng = np.real(tran.v("ng")).astype(float)
        ind = np.real(tran.i("VL")).astype(float)

        # Panel 0: lx waveform, rail and period references, rise_above_supply marker.
        (lx_curve,) = lx_panel.curves
        np.testing.assert_allclose(lx_curve.x, t)
        np.testing.assert_allclose(lx_curve.y, lx)
        self.assertEqual(
            [(r.axis, r.value, r.label) for r in lx_panel.references],
            [
                (Side.Y, 0.0, "vss"),
                (Side.Y, _V, "supply"),
                (Side.X, start, "last period"),
                (Side.X, stop, ""),
            ],
        )
        (rise_mk,) = lx_panel.markers
        self.assertEqual(rise_mk.field, "rise_above_supply")
        self.assertTrue(rise_mk.HasField("value"))
        self.assertAlmostEqual(
            rise_mk.value, value_in(found.rise_above_supply, "V"), places=12
        )
        self.assertAlmostEqual(
            rise_mk.y, float(np.interp(rise_mk.x, lx_curve.x, lx_curve.y)), places=12
        )
        self.assertAlmostEqual(rise_mk.y - _V, rise_mk.value, places=12)

        # Panel 1: per-period -min(lx) points matching saved lx samples in each
        # period, ending at result.undershoot.
        (under_curve,) = under_panel.curves
        self.assertEqual(under_curve.kind, CurveKind.POINTS)
        expected_u_x, expected_u_y = _expected_period_min_neg(tran, 12, _T)
        np.testing.assert_allclose(under_curve.x, expected_u_x, rtol=1e-12, atol=1e-18)
        np.testing.assert_allclose(under_curve.y, expected_u_y, rtol=1e-12, atol=1e-15)
        (under_mk,) = under_panel.markers
        self.assertEqual(under_mk.field, "undershoot")
        self.assertFalse(under_mk.HasField("value"))
        self.assertAlmostEqual(under_mk.x, expected_u_x[-1], places=15)
        self.assertAlmostEqual(under_mk.y, expected_u_y[-1], places=12)
        self.assertAlmostEqual(under_mk.y, value_in(found.undershoot, "V"), places=12)
        self.assertEqual(
            (under_mk.x, under_mk.y), (under_curve.x[-1], under_curve.y[-1])
        )

        # Panel 2: saved gate voltages pg and ng.
        self.assertEqual([c.name for c in gate_panel.curves], ["pg", "ng"])
        np.testing.assert_allclose(gate_panel.curves[0].x, t)
        np.testing.assert_allclose(gate_panel.curves[0].y, pg)
        np.testing.assert_allclose(gate_panel.curves[1].x, t)
        np.testing.assert_allclose(gate_panel.curves[1].y, ng)

        # Panel 3: inductor current, last-period average bar, and two markers.
        self.assertEqual(
            [c.name for c in ind_panel.curves], ["inductor", "last-period average"]
        )
        ind_curve, avg_curve = ind_panel.curves
        np.testing.assert_allclose(ind_curve.x, t)
        np.testing.assert_allclose(ind_curve.y, ind)
        avg = value_in(found.inductor_current, "A")
        self.assertEqual(list(avg_curve.x), [start, stop])
        self.assertEqual(list(avg_curve.y), [avg, avg])
        by_field = {m.field: m for m in ind_panel.markers}
        self.assertEqual(set(by_field), {"inductor_minimum", "inductor_current"})
        min_mk = by_field["inductor_minimum"]
        self.assertAlmostEqual(
            min_mk.y, value_in(found.inductor_minimum, "A"), places=12
        )
        self.assertAlmostEqual(
            min_mk.y, float(np.interp(min_mk.x, ind_curve.x, ind_curve.y)), places=12
        )
        avg_mk = by_field["inductor_current"]
        self.assertEqual((avg_mk.x, avg_mk.y), (stop, avg))

        # Panel 4: running energy loss in the last period; verify endpoints AND
        # interior points against `analysis.integral` of the fixture's currents.
        (en_curve,) = en_panel.curves
        en_x = np.asarray(en_curve.x, dtype=float)
        en_y = np.asarray(en_curve.y, dtype=float)
        self.assertEqual((float(en_x[0]), float(en_x[-1])), (start, stop))
        self.assertEqual(float(en_y[0]), 0.0)
        energy_j = value_in(found.energy, "J")
        self.assertEqual(float(en_y[-1]), energy_j)
        (en_mk,) = en_panel.markers
        self.assertEqual((en_mk.x, en_mk.y, en_mk.field), (stop, energy_j, "energy"))
        self.assertGreater(len(en_x), 20)
        interior_indices = [
            1,
            len(en_x) // 6,
            len(en_x) // 3,
            len(en_x) // 2,
            (2 * len(en_x)) // 3,
            (5 * len(en_x)) // 6,
            len(en_x) - 2,
        ]
        interior_values = [float(en_y[i]) for i in interior_indices]
        self.assertTrue(any(abs(v) > 1e-12 for v in interior_values))
        self.assertTrue(any(abs(v - energy_j) > 1e-12 for v in interior_values))
        for idx in interior_indices:
            expected_e = _expected_running_energy_at(tran, start, float(en_x[idx]), _V)
            self.assertTrue(
                math.isclose(
                    float(en_y[idx]), expected_e, rel_tol=1e-11, abs_tol=1e-22
                ),
                f"at t={en_x[idx]}: got {en_y[idx]}, expected {expected_e}",
            )

        # Placed fields and explicit accounting for every Quantity of the result.
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in shown.fields],
            [
                ("undershoot", 1, Side.Y),
                ("inductor_minimum", 3, Side.Y),
                ("inductor_current", 3, Side.Y),
                ("energy", 4, Side.Y),
            ],
        )
        descriptor = found.DESCRIPTOR
        assert descriptor is not None
        quantities = {
            f.name
            for f in descriptor.fields
            if f.message_type is not None
            and f.message_type.full_name == "ledare.Quantity"
            and not f.is_repeated
        }
        placed = {f.field for f in shown.fields}
        self.assertEqual(quantities - placed, set(_UNPLACED))
        for field, why in _UNPLACED.items():
            self.assertTrue(why.strip(), field)
        placed_on = {(f.panel, f.field) for f in shown.fields}
        for panel_index, panel in enumerate(shown.panels):
            for mk in panel.markers:
                if (panel_index, mk.field) in placed_on:
                    self.assertGreaterEqual(mk.x, shown.open_x.low)
                    self.assertLessEqual(mk.x, shown.open_x.high)
        self.assertGreaterEqual(rise_mk.x, shown.open_x.low)
        self.assertLessEqual(rise_mk.x, shown.open_x.high)

    def test_show_with_positive_undershoot_and_with_strictly_positive_lx(self) -> None:
        """Both positive undershoot with rise above supply and strictly
        positive lx (negative undershoot, no dip below vss) place their
        markers on their curves and agree with `extract`."""
        cases = (
            ("undershoot_and_rise", -0.65, _V + 0.08),
            ("no_undershoot_above_vss", 0.20, _V - 0.10),
        )
        for name, lx_low, lx_high in cases:
            with self.subTest(case=name):
                found, shown, tran = _run_program(
                    _parameters(periods=4),
                    testbench=_converter(lx_low=lx_low, lx_high=lx_high),
                )
                lx_panel, under_panel = shown.panels[0], shown.panels[1]
                (rise_mk,) = lx_panel.markers
                (under_mk,) = under_panel.markers
                expected_u_x, expected_u_y = _expected_period_min_neg(tran, 4, _T)
                np.testing.assert_allclose(
                    under_panel.curves[0].x, expected_u_x, rtol=1e-12, atol=1e-18
                )
                np.testing.assert_allclose(
                    under_panel.curves[0].y, expected_u_y, rtol=1e-12, atol=1e-15
                )
                self.assertAlmostEqual(
                    value_in(found.undershoot, "V"), -lx_low, places=6
                )
                self.assertAlmostEqual(
                    value_in(found.rise_above_supply, "V"), lx_high - _V, places=6
                )
                self.assertAlmostEqual(under_mk.x, expected_u_x[-1], places=15)
                self.assertAlmostEqual(under_mk.y, expected_u_y[-1], places=12)
                self.assertAlmostEqual(
                    under_mk.y, value_in(found.undershoot, "V"), places=12
                )
                self.assertEqual(
                    (under_mk.x, under_mk.y),
                    (under_panel.curves[0].x[-1], under_panel.curves[0].y[-1]),
                )
                self.assertAlmostEqual(
                    rise_mk.value, value_in(found.rise_above_supply, "V"), places=12
                )
                self.assertAlmostEqual(
                    rise_mk.y,
                    float(
                        np.interp(rise_mk.x, lx_panel.curves[0].x, lx_panel.curves[0].y)
                    ),
                    places=12,
                )

    def test_show_in_discontinuous_conduction(self) -> None:
        """At light load the inductor current reverses below 0 A; `minimum` is
        placed on y and sits on the inductor curve at the negative minimum."""
        found, shown, _ = _run_program(
            _parameters(periods=12), testbench=_converter(load_r=5 * _R)
        )
        ind_min = value_in(found.inductor_minimum, "A")
        self.assertLess(ind_min, 0.0)
        ind_panel = shown.panels[3]
        ind_curve = ind_panel.curves[0]
        min_mk = next(m for m in ind_panel.markers if m.field == "inductor_minimum")
        self.assertAlmostEqual(min_mk.y, ind_min, places=12)
        self.assertAlmostEqual(
            min_mk.y, float(np.interp(min_mk.x, ind_curve.x, ind_curve.y)), places=12
        )
        self.assertIn(
            ("inductor_minimum", 3, Side.Y),
            [(f.field, f.panel, f.axis) for f in shown.fields],
        )

    def test_show_two_periods_and_one_period(self) -> None:
        """With two periods (the least `plan` accepts), `extract` gives a large
        `inductor_drift` and `show` draws both periods' `-min(lx)` and the
        unsettled current. For one period, `show` accepts `extract`'s result
        directly, draws one period and passes `figure.check`."""
        found_two, shown_two, tran_two = _run_program(_parameters(periods=2))
        self.assertGreater(value_in(found_two.inductor_drift, "1"), 0.05)
        expected_two_x, expected_two_y = _expected_period_min_neg(tran_two, 2, _T)
        np.testing.assert_allclose(
            shown_two.panels[1].curves[0].x, expected_two_x, rtol=1e-12, atol=1e-18
        )
        np.testing.assert_allclose(
            shown_two.panels[1].curves[0].y, expected_two_y, rtol=1e-12, atol=1e-15
        )
        self.assertTrue(shown_two.HasField("open_x"))
        self.assertTrue(
            math.isclose(shown_two.open_x.low, 0.9 * _T, rel_tol=1e-12),
            f"open_x.low={shown_two.open_x.low}, expected {0.9 * _T}",
        )
        self.assertEqual(shown_two.open_x.high, 2 * _T)
        self.assertFalse(
            any(m.field == "inductor_drift" for m in shown_two.panels[3].markers)
        )
        placed_two = {(f.panel, f.field) for f in shown_two.fields}
        for panel_index, panel in enumerate(shown_two.panels):
            for mk in panel.markers:
                if (panel_index, mk.field) in placed_two:
                    self.assertGreaterEqual(mk.x, shown_two.open_x.low)
                    self.assertLessEqual(mk.x, shown_two.open_x.high)

        # One period only: `plan` refuses it (tested above), and `show` with
        # `extract`'s result draws one period and passes `figure.check`.
        bench = _converter()
        (condition,) = nominal.resolve(_PDK)
        bench_fixture = fixture_proto(bench)
        (compiled_resp,) = compile_responses(
            protocol_pb2.CompileInputs(
                pdk=_PDK.descriptor,
                fixtures={"converter": bench_fixture},
                calls=[
                    protocol_pb2.CompileCall(
                        id="one",
                        fixture="converter",
                        condition=condition_proto(condition),
                    )
                ],
            ),
            protocol_pb2.Responses(
                responses=[
                    protocol_pb2.Response(
                        id="one",
                        planned=protocol_pb2.Planned(
                            plans=[
                                simulation_proto(
                                    Simulation(
                                        analyses=(Tran(_EDGE, _T, max_step_s=_EDGE),)
                                    )
                                )
                            ]
                        ),
                    )
                ]
            ),
        ).responses
        assert compiled_resp.WhichOneof("outcome") == "planned", compiled_resp
        (sim,) = compiled_resp.planned.simulations
        ngspice, environment = _ngspice()
        sim_res = simulation_result(
            sim.session,
            kernel.execute(
                sim.request,
                pdk_lib.models_root(_PDK),
                ngspice,
                environment,
                timeout=60,
            ),
            bench_fixture,
            _PDK.descriptor,
            sim.probes,
        )
        one_params = _parameters(periods=1)
        extracted_one = _call(
            protocol_pb2.Request(
                id="extract_one",
                parameters=pack(one_params),
                fixture="converter",
                extract=protocol_pb2.Extract(results=[sim_res]),
            ),
            testbench=bench,
        )
        assert extracted_one.WhichOneof("outcome") == "result", extracted_one
        shown_one_resp = _call(
            protocol_pb2.Request(
                id="show_one",
                parameters=pack(one_params),
                fixture="converter",
                show=protocol_pb2.Show(results=[sim_res], result=extracted_one.result),
            ),
            testbench=bench,
        )
        assert shown_one_resp.WhichOneof("outcome") == "figure", shown_one_resp
        shown_one = shown_one_resp.figure
        tran_one = results_of([sim_res], WorkflowState()).sessions[0][0]
        expected_one_x, expected_one_y = _expected_period_min_neg(tran_one, 1, _T)
        self.assertTrue(shown_one.HasField("open_x"))
        self.assertEqual(shown_one.open_x.low, 0.0)
        self.assertEqual(shown_one.open_x.high, _T)
        np.testing.assert_allclose(
            shown_one.panels[1].curves[0].x, expected_one_x, rtol=1e-12, atol=1e-18
        )
        np.testing.assert_allclose(
            shown_one.panels[1].curves[0].y, expected_one_y, rtol=1e-12, atol=1e-15
        )
        (one_under_mk,) = shown_one.panels[1].markers
        self.assertAlmostEqual(one_under_mk.x, expected_one_x[-1], places=15)
        self.assertAlmostEqual(one_under_mk.y, expected_one_y[-1], places=12)
        self.assertEqual(
            list(shown_one.panels[3].curves[1].x),
            [0.0, _T],
        )
        self.assertFalse(
            any(m.field == "inductor_drift" for m in shown_one.panels[3].markers)
        )
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in shown_one.fields],
            [
                ("undershoot", 1, Side.Y),
                ("inductor_minimum", 3, Side.Y),
                ("inductor_current", 3, Side.Y),
                ("energy", 4, Side.Y),
            ],
        )
        placed_one = {(f.panel, f.field) for f in shown_one.fields}
        for panel_index, panel in enumerate(shown_one.panels):
            for mk in panel.markers:
                if (panel_index, mk.field) in placed_one:
                    self.assertGreaterEqual(mk.x, shown_one.open_x.low)
                    self.assertLessEqual(mk.x, shown_one.open_x.high)


if __name__ == "__main__":
    unittest.main()
