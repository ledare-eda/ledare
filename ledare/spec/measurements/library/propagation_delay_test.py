# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""PropagationDelay (propagation_delay.py), run as its program on gates of
Ledare's own whose delays their circuits give: an input pulse of edges far
shorter than `_TAU` through a resistor into a capacitor, a non-inverting
gate, and through an ideal inverter, a voltage-controlled source, into
another. Each output crosses half the supply `_TAU` ln 2 after the edge
that drives it from a rail, and, from the level that it reached by the
pulse's other edge, `_TAU` ln(2 (1 - exp(-_WIDTH / _TAU))) after that edge.
"""

from __future__ import annotations

import math
import unittest

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.spec.measurements import analysis, protocol_pb2
from ledare.spec.measurements.figure_pb2 import Figure, Side
from ledare.spec.measurements.framework.decode import fixture_view
from ledare.spec.measurements.framework.measured import library_program, measured, shown
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.harness import program, run
from ledare.spec.measurements.library.propagation_delay_pb2 import (
    PropagationDelayParameters,
    PropagationDelayResult,
)
from ledare.spec.measurements.protocol import (
    pack,
    unpack,
)
from ledare.spec.measurements.roles_pb2 import Net

_PDK = pdk_lib.load("gf180mcuD")

_SUPPLY = 1.8
_R = 500.0
_C = 1e-12
_TAU = _R * _C
_WIDTH = 4e-9
_EDGE = 1e-12

# From a rail, and from the level that the pulse's width reaches.
_FROM_RAIL = _TAU * math.log(2)
_FROM_WIDTH = _TAU * math.log(2 * (1 - math.exp(-_WIDTH / _TAU)))


def _gates() -> Block:
    """VIN's pulse, rising at 1 ns and falling `_WIDTH` later, into RB and
    CB, and, inverted by EI from the supply, into RI and CI."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VDD", parts.vsource(_SUPPLY), p="vdd", n="gnd")
    netlist.add(
        "VIN",
        parts.vsource(
            0.0,
            transient=parts.pulse(
                0.0,
                _SUPPLY,
                delay_s=1e-9,
                rise_s=_EDGE,
                fall_s=_EDGE,
                width_s=_WIDTH,
                period_s=10e-9,
            ),
        ),
        p="in",
        n="gnd",
    )
    netlist.add("RB", parts.resistor(_R), a="in", b="buffered")
    netlist.add("CB", parts.capacitor(_C), a="buffered", b="gnd")
    netlist.add("EI", parts.vcvs(1.0), p="m", n="vdd", cp="gnd", cn="in")
    netlist.add("RI", parts.resistor(_R), a="m", b="inverted")
    netlist.add("CI", parts.capacitor(_C), a="inverted", b="gnd")
    return netlist.build("gates", [ground("gnd")])


def _parameters(output: str, *, inverting: bool) -> PropagationDelayParameters:
    return PropagationDelayParameters(
        input=Net(name="in"),
        output=Net(name=output),
        level=Quantity(value=_SUPPLY / 2, unit="V"),
        inverting=inverting,
        step=Quantity(value=1e-12, unit="s"),
        stop=Quantity(value=8e-9, unit="s"),
        max_step=Quantity(value=5e-12, unit="s"),
    )


def _delays(output: str, *, inverting: bool) -> PropagationDelayResult:
    return unpack(
        measured(
            "propagation_delay",
            _parameters(output, inverting=inverting),
            _gates(),
            _PDK,
        ),
        PropagationDelayResult,
    )


def _transient_result(
    t: np.ndarray,
    vin: np.ndarray,
    vout: np.ndarray,
    output_net: str,
) -> protocol_pb2.AnalysisResult:
    """A decoded transient `AnalysisResult` holding `in` and `output_net`."""
    return protocol_pb2.AnalysisResult(
        sweep=protocol_pb2.Series(real=t.tolist()),
        voltages=[
            protocol_pb2.Named(
                name="in", values=protocol_pb2.Series(real=vin.tolist())
            ),
            protocol_pb2.Named(
                name=output_net, values=protocol_pb2.Series(real=vout.tolist())
            ),
        ],
        ground="gnd",
    )


def _synthetic_shown(
    t: np.ndarray,
    vin: np.ndarray,
    vout: np.ndarray,
    *,
    level: float = 0.5,
    inverting: bool = False,
) -> tuple[PropagationDelayResult, Figure]:
    """Extracts and shows `PropagationDelay` through its program on a
    synthetic transient `(t, vin, vout)`."""
    output = "inverted" if inverting else "buffered"
    params = PropagationDelayParameters(
        input=Net(name="in"),
        output=Net(name=output),
        level=Quantity(value=level, unit="V"),
        inverting=inverting,
        step=Quantity(value=1e-12, unit="s"),
        stop=Quantity(value=float(t[-1]), unit="s"),
        max_step=Quantity(value=5e-12, unit="s"),
    )
    sim_result = protocol_pb2.SimulationResult(
        analyses=[_transient_result(t, vin, vout, output)]
    )
    fixture = fixture_proto(_gates())
    view = fixture_view(fixture, _PDK.descriptor)
    path = program(library_program("propagation_delay"))
    (extracted,) = run(
        path,
        protocol_pb2.Requests(
            pdk=_PDK.descriptor,
            fixtures={"fixture": fixture},
            views={"fixture": view},
            requests=[
                protocol_pb2.Request(
                    id="extract",
                    parameters=pack(params),
                    fixture="fixture",
                    extract=protocol_pb2.Extract(results=[sim_result]),
                )
            ],
        ),
    ).responses
    assert extracted.WhichOneof("outcome") == "result", extracted
    (shown_resp,) = run(
        path,
        protocol_pb2.Requests(
            pdk=_PDK.descriptor,
            fixtures={"fixture": fixture},
            views={"fixture": view},
            requests=[
                protocol_pb2.Request(
                    id="show",
                    parameters=pack(params),
                    fixture="fixture",
                    show=protocol_pb2.Show(
                        results=[sim_result], result=extracted.result
                    ),
                )
            ],
        ),
    ).responses
    assert shown_resp.WhichOneof("outcome") == "figure", shown_resp
    return unpack(extracted.result, PropagationDelayResult), shown_resp.figure


class PropagationDelayTest(unittest.TestCase):
    def test_a_non_inverting_gate_s_output_follows_each_input_edge(self) -> None:
        found = _delays("buffered", inverting=False)
        self.assertEqual(found.rising.unit, "s")
        self.assertAlmostEqual(value_in(found.rising, "s"), _FROM_RAIL, delta=1e-12)
        self.assertAlmostEqual(value_in(found.falling, "s"), _FROM_WIDTH, delta=1e-12)

    def test_an_inverting_gate_s_output_follows_the_other_edge(self) -> None:
        found = _delays("inverted", inverting=True)
        self.assertAlmostEqual(value_in(found.falling, "s"), _FROM_RAIL, delta=1e-12)
        self.assertAlmostEqual(value_in(found.rising, "s"), _FROM_WIDTH, delta=1e-12)

    def test_it_shows_both_edges_cropped_around_their_crossings(self) -> None:
        """Both non-inverting and inverting gates: two panels with their own
        x axes, each cropped to its transition with the input crossing at 0
        and the output crossing at the extracted delay, both fields placed
        with no gaps."""
        level = _SUPPLY / 2
        for output, inverting in (("buffered", False), ("inverted", True)):
            with self.subTest(output=output, inverting=inverting):
                packed, figure = shown(
                    "propagation_delay",
                    _parameters(output, inverting=inverting),
                    _gates(),
                    _PDK,
                )
                found = unpack(packed, PropagationDelayResult)
                self.assertFalse(figure.shared_x)
                rising_panel, falling_panel = figure.panels
                expected_panels = (
                    (
                        rising_panel,
                        "rising",
                        value_in(found.rising, "s"),
                        "falling" if inverting else "rising",
                        "rising",
                        "input fall" if inverting else "input rise",
                        "output rising",
                    ),
                    (
                        falling_panel,
                        "falling",
                        value_in(found.falling, "s"),
                        "rising" if inverting else "falling",
                        "falling",
                        "input rise" if inverting else "input fall",
                        "output falling",
                    ),
                )
                for (
                    panel,
                    field,
                    delay,
                    in_dir,
                    out_dir,
                    drive_label,
                    out_label,
                ) in expected_panels:
                    self.assertEqual(
                        (panel.x.label, panel.x.unit, panel.x.log),
                        (f"time from {drive_label}", "s", False),
                    )
                    self.assertEqual(
                        (panel.y.label, panel.y.unit, panel.y.log),
                        (f"voltage, {out_label}", "V", False),
                    )
                    out_curve, in_curve = panel.curves
                    self.assertEqual(
                        (out_curve.name, in_curve.name), ("output", "input")
                    )
                    self.assertEqual(list(out_curve.x), list(in_curve.x))
                    # Cropped strictly around this edge, not containing the other.
                    self.assertLess(out_curve.x[0], 0.0)
                    self.assertGreater(out_curve.x[-1], delay)
                    self.assertLess(out_curve.x[-1] - out_curve.x[0], _WIDTH)
                    # Crossings match what extract read, within the transient's step.
                    in_cross = analysis.crossing(
                        np.asarray(in_curve.x),
                        np.asarray(in_curve.y),
                        level,
                        in_dir,
                    )
                    out_cross = analysis.crossing(
                        np.asarray(out_curve.x),
                        np.asarray(out_curve.y),
                        level,
                        out_dir,
                    )
                    self.assertAlmostEqual(in_cross, 0.0, delta=1e-12)
                    self.assertAlmostEqual(out_cross, delay, delta=1e-12)
                    self.assertEqual(
                        [(r.axis, r.value, r.label) for r in panel.references],
                        [(Side.Y, level, "level")],
                    )
                    in_mk, out_mk = panel.markers
                    self.assertEqual(
                        (in_mk.x, in_mk.y, in_mk.label, in_mk.field),
                        (0.0, level, "input", ""),
                    )
                    self.assertFalse(in_mk.HasField("value"))
                    self.assertEqual(
                        (out_mk.x, out_mk.y, out_mk.label, out_mk.field),
                        (delay, level, field, field),
                    )
                    self.assertFalse(out_mk.HasField("value"))
                self.assertEqual(
                    [(f.field, f.panel, f.axis) for f in figure.fields],
                    [("rising", 0, Side.X), ("falling", 1, Side.X)],
                )
                # Every singular quantity of its result is placed: no gap.
                descriptor = found.DESCRIPTOR
                assert descriptor is not None
                quantities = {
                    f.name
                    for f in descriptor.fields
                    if f.message_type is not None
                    and f.message_type.full_name == "ledare.Quantity"
                    and not f.is_repeated
                }
                self.assertEqual(quantities - {f.field for f in figure.fields}, set())
                self.assertIn("rising", figure.caption)
                self.assertIn("falling", figure.caption)

    def _assert_panel_window(
        self, figure: Figure, found: PropagationDelayResult
    ) -> None:
        """Every panel's abscissa is non-empty and strictly increasing and
        holds both its input and output crossing markers."""
        delays = (value_in(found.rising, "s"), value_in(found.falling, "s"))
        for panel, delay in zip(figure.panels, delays, strict=True):
            out_curve, in_curve = panel.curves
            self.assertEqual(list(out_curve.x), list(in_curve.x))
            xs = np.asarray(out_curve.x)
            self.assertGreaterEqual(len(xs), 2)
            self.assertTrue(np.all(np.diff(xs) > 0))
            self.assertLessEqual(xs[0], 0.0)
            self.assertGreaterEqual(xs[-1], 0.0)
            self.assertLessEqual(xs[0], delay)
            self.assertGreaterEqual(xs[-1], delay)

    def test_slow_overlapping_edges_are_shown_whole(self) -> None:
        """Close, slowly rising edges followed by a sharp fall: the rising
        panel's curves reach each waveform's peak, the falling panel's reach
        0 V, and the two panels' windows overlap."""
        t = np.arange(10, dtype=float) * 1e-9
        vin = np.array([0.0, 0.0, 0.4, 0.6, 0.8, 1.0, 0.9, 0.0, 0.0, 0.0])
        vout = np.array([0.0, 0.0, 0.2, 0.55, 0.7, 0.85, 1.0, 0.0, 0.0, 0.0])
        found, figure = _synthetic_shown(t, vin, vout, level=0.5, inverting=False)
        self._assert_panel_window(figure, found)
        in_rise = analysis.crossing(t, vin, 0.5, "rising")
        in_fall = analysis.crossing(t, vin, 0.5, "falling")
        # Rising panel: both input and output reach their 1 V peak.
        rise_out, rise_in = figure.panels[0].curves
        self.assertEqual(min(rise_in.y), 0.0)
        self.assertEqual(max(rise_in.y), 1.0)
        self.assertEqual(min(rise_out.y), 0.0)
        self.assertEqual(max(rise_out.y), 1.0)
        # Falling panel: both input and output reach 0 V.
        fall_out, fall_in = figure.panels[1].curves
        self.assertEqual(min(fall_in.y), 0.0)
        self.assertEqual(min(fall_out.y), 0.0)
        # The two panels' absolute time windows overlap around the 1 V peak.
        rise_hi = in_rise + rise_out.x[-1]
        fall_lo = in_fall + fall_out.x[0]
        self.assertGreater(rise_hi, fall_lo)

    def test_slow_rise_with_shelf_reaches_ninety_percent(self) -> None:
        """A rise that pauses on an 0.85 V shelf before ramping to 1 V is
        not clipped at the shelf: the rising panel extends past the shelf to
        where the signals reach 90 % of their swing."""
        t = np.arange(80, dtype=float) * 1e-9
        v = np.zeros_like(t)
        v[20] = 0.65
        v[21:52] = 0.85
        v[52:57] = np.linspace(0.88, 1.0, 5)
        v[57:66] = 1.0
        found, figure = _synthetic_shown(t, v, v, level=0.5, inverting=False)
        self._assert_panel_window(figure, found)
        in_rise = analysis.crossing(t, v, 0.5, "rising")
        rise_out, rise_in = figure.panels[0].curves
        # 90 % of the 0-to-1 V swing is reached at 53 ns (0.91 V), past the
        # 21-to-51 ns shelf.
        self.assertGreaterEqual(in_rise + rise_out.x[-1], 53e-9)
        self.assertGreaterEqual(max(rise_out.y), 0.9)
        self.assertGreaterEqual(max(rise_in.y), 0.9)

    def test_isolated_blip_or_nan_does_not_widen_the_window(self) -> None:
        """An isolated 0.2 V blip or a NaN sample long after a falling edge
        does not widen the falling panel."""
        t = np.arange(80, dtype=float) * 1e-9
        vin = np.where((t >= 10e-9) & (t <= 50e-9), 1.0, 0.0)
        clean_found, clean_fig = _synthetic_shown(
            t, vin, vin, level=0.5, inverting=False
        )
        self._assert_panel_window(clean_fig, clean_found)
        in_fall = analysis.crossing(t, vin, 0.5, "falling")
        clean_fall = clean_fig.panels[1].curves[0]
        self.assertGreater(in_fall + clean_fall.x[0], 45e-9)
        self.assertLess(in_fall + clean_fall.x[-1], 55e-9)

        for disturbance in (0.2, math.nan):
            with self.subTest(disturbance=disturbance):
                vout = vin.copy()
                vout[69] = disturbance
                found, figure = _synthetic_shown(
                    t, vin, vout, level=0.5, inverting=False
                )
                self._assert_panel_window(figure, found)
                fall_out = figure.panels[1].curves[0]
                self.assertEqual(fall_out.x[0], clean_fall.x[0])
                self.assertEqual(fall_out.x[-1], clean_fall.x[-1])

        # A NaN before 90 % is reached stops the edge walk at the last finite
        # sample before it rather than scanning past it.
        vout_early_nan = vin.copy()
        vout_early_nan[10] = 0.7
        vout_early_nan[11] = math.nan
        vout_early_nan[12:51] = 0.7
        vout_early_nan[25] = 1.0
        found_nan, fig_nan = _synthetic_shown(
            t, vin, vout_early_nan, level=0.5, inverting=False
        )
        self._assert_panel_window(fig_nan, found_nan)
        in_rise = analysis.crossing(t, vin, 0.5, "rising")
        rise_out = fig_nan.panels[0].curves[0]
        self.assertLess(in_rise + rise_out.x[-1], 15e-9)

    def test_long_flat_stretches_are_cropped_away(self) -> None:
        """Long flat rails before and after each edge are cropped so each
        panel covers only a small fraction of the transient."""
        t = np.linspace(0.0, 100e-9, 2001)
        vin = np.where(
            t < 20e-9,
            0.0,
            np.where(
                t < 20.2e-9,
                (t - 20e-9) / 0.2e-9,
                np.where(
                    t < 70e-9,
                    1.0,
                    np.where(t < 70.2e-9, 1.0 - (t - 70e-9) / 0.2e-9, 0.0),
                ),
            ),
        )
        vout = np.where(
            t < 20.1e-9,
            0.0,
            np.where(
                t < 20.5e-9,
                (t - 20.1e-9) / 0.4e-9,
                np.where(
                    t < 70.1e-9,
                    1.0,
                    np.where(t < 70.5e-9, 1.0 - (t - 70.1e-9) / 0.4e-9, 0.0),
                ),
            ),
        )
        found, figure = _synthetic_shown(t, vin, vout, level=0.5, inverting=False)
        self._assert_panel_window(figure, found)
        for panel in figure.panels:
            out_curve = panel.curves[0]
            width = out_curve.x[-1] - out_curve.x[0]
            self.assertLess(width, 0.05 * float(t[-1] - t[0]))
            self.assertEqual(min(out_curve.y), 0.0)
            self.assertEqual(max(out_curve.y), 1.0)

    def test_a_brief_kick_past_the_rail_sets_no_rail(self) -> None:
        """A gate that holds 1 V and kicks to 1.2 V for a moment at its
        falling edge: the rising panel is cropped to the rising edge, as
        without the kick, since the rail is where the output stays."""
        t = np.linspace(0.0, 100e-9, 2001)
        clean = np.interp(
            t, [0.0, 20e-9, 20.2e-9, 70e-9, 70.2e-9, 100e-9], [0, 0, 1, 1, 0, 0]
        )
        kicked = np.interp(
            t,
            [0.0, 20e-9, 20.2e-9, 69.8e-9, 69.9e-9, 70e-9, 70.2e-9, 100e-9],
            [0, 0, 1, 1, 1.2, 1, 0, 0],
        )
        _, clean_figure = _synthetic_shown(t, clean, clean, level=0.5)
        found, figure = _synthetic_shown(t, kicked, kicked, level=0.5)
        self._assert_panel_window(figure, found)
        rise, clean_rise = figure.panels[0].curves[0], clean_figure.panels[0].curves[0]
        self.assertEqual((rise.x[0], rise.x[-1]), (clean_rise.x[0], clean_rise.x[-1]))
        self.assertLess(rise.x[-1] - rise.x[0], 0.01 * float(t[-1]))

    def test_unsettled_output_extends_to_the_transient_end(self) -> None:
        """An output that has not reached 90 % of its swing by the
        transient's end extends its panel to the transient's end."""
        t = np.linspace(0.0, 10e-9, 1001)
        vin = np.where(
            t < 1e-9,
            0.0,
            np.where(
                t < 1.02e-9,
                (t - 1e-9) / 0.02e-9,
                np.where(
                    t < 5e-9,
                    1.0,
                    np.where(t < 5.02e-9, 1.0 - (t - 5e-9) / 0.02e-9, 0.0),
                ),
            ),
        )
        vout = np.where(
            t < 1e-9,
            0.0,
            np.where(
                t < 5e-9,
                1.0 - np.exp(-(t - 1e-9) / 0.4e-9),
                (1.0 - np.exp(-4.0 / 0.4)) * np.exp(-(t - 5e-9) / 5.0e-9),
            ),
        )
        found, figure = _synthetic_shown(t, vin, vout, level=0.5, inverting=False)
        self._assert_panel_window(figure, found)
        in_fall = analysis.crossing(t, vin, 0.5, "falling")
        fall_out = figure.panels[1].curves[0]
        self.assertAlmostEqual(in_fall + fall_out.x[-1], t[-1], places=15)
        self.assertAlmostEqual(fall_out.y[-1], float(vout[-1]), places=12)

    def test_ringing_across_level_ends_at_the_first_extreme(self) -> None:
        """When an output rings back across the timing level before reaching
        90 % of its swing, the edge ends at the first extreme between its
        crossing and that back-crossing, with both markers inside."""
        t = np.linspace(0.0, 20e-9, 2001)
        vin = np.where(
            t < 1e-9,
            0.0,
            np.where(
                t < 1.02e-9,
                (t - 1e-9) / 0.02e-9,
                np.where(
                    t < 15e-9,
                    1.0,
                    np.where(t < 15.02e-9, 1.0 - (t - 15e-9) / 0.02e-9, 0.0),
                ),
            ),
        )
        # Rising edge peaks at 0.8 V (1.4 ns), rings back across 0.5 V to 0.2 V
        # (2.0 ns), and only reaches 1.0 V at 10 ns.
        vout_rise = np.interp(
            t,
            [0.0, 1.0e-9, 1.4e-9, 2.0e-9, 10.0e-9, 15.0e-9, 15.2e-9, 20.0e-9],
            [0.0, 0.0, 0.8, 0.2, 1.0, 1.0, 0.0, 0.0],
        )
        self.assertGreater(len(analysis.crossings(t, vout_rise, 0.5, "rising")), 1)
        found_r, fig_r = _synthetic_shown(t, vin, vout_rise, level=0.5, inverting=False)
        self._assert_panel_window(fig_r, found_r)
        in_rise = analysis.crossing(t, vin, 0.5, "rising")
        rise_out = fig_r.panels[0].curves[0]
        self.assertGreaterEqual(in_rise + rise_out.x[-1], 1.4e-9)
        self.assertLess(in_rise + rise_out.x[-1], 2.0e-9)
        self.assertAlmostEqual(max(rise_out.y), 0.8, places=6)

        # Falling edge bottoms at 0.2 V (15.4 ns), rings back across 0.5 V to
        # 0.7 V (16.0 ns), and only reaches 0.0 V at 19 ns.
        vout_fall = np.interp(
            t,
            [0.0, 1.0e-9, 1.2e-9, 15.0e-9, 15.4e-9, 16.0e-9, 19.0e-9, 20.0e-9],
            [0.0, 0.0, 1.0, 1.0, 0.2, 0.7, 0.0, 0.0],
        )
        self.assertGreater(len(analysis.crossings(t, vout_fall, 0.5, "falling")), 1)
        found_f, fig_f = _synthetic_shown(t, vin, vout_fall, level=0.5, inverting=False)
        self._assert_panel_window(fig_f, found_f)
        in_fall = analysis.crossing(t, vin, 0.5, "falling")
        fall_out = fig_f.panels[1].curves[0]
        self.assertGreaterEqual(in_fall + fall_out.x[-1], 15.4e-9)
        self.assertLess(in_fall + fall_out.x[-1], 16.0e-9)
        self.assertAlmostEqual(min(fall_out.y), 0.2, places=6)

    def test_close_edges_and_inverting_gate_show_both_transitions_whole(self) -> None:
        """Close edges (where the output peaks only after the input has
        already returned) and an inverting gate with pre-edge feedthrough
        kicks both keep every transition whole without pulling in the next
        edge's kick."""
        # Close edges on a short pulse where output peaks after input falls.
        t_close = np.linspace(0.0, 5e-9, 501)
        vin_close = np.where((t_close >= 1e-9) & (t_close < 1.4e-9), 1.0, 0.0)
        dt = float(t_close[1] - t_close[0])
        v1 = 0.0
        v2 = 0.0
        out_samples: list[float] = []
        for vi in vin_close:
            v1 += (float(vi) - v1) * (dt / 0.15e-9)
            v2 += (v1 - v2) * (dt / 0.25e-9)
            out_samples.append(v2)
        vout_close = np.array(out_samples)
        peak_val = float(vout_close.max())
        peak_t = float(t_close[int(np.argmax(vout_close))])
        found_c, fig_c = _synthetic_shown(
            t_close, vin_close, vout_close, level=0.5, inverting=False
        )
        self._assert_panel_window(fig_c, found_c)
        in_rise = analysis.crossing(t_close, vin_close, 0.5, "rising")
        in_fall = analysis.crossing(t_close, vin_close, 0.5, "falling")
        rise_out = fig_c.panels[0].curves[0]
        fall_out = fig_c.panels[1].curves[0]
        self.assertGreaterEqual(in_rise + rise_out.x[-1], peak_t)
        self.assertAlmostEqual(max(rise_out.y), peak_val, delta=1e-3)
        self.assertLessEqual(in_fall + fall_out.x[0], peak_t)
        self.assertAlmostEqual(max(fall_out.y), peak_val, delta=1e-3)
        self.assertLess(fall_out.y[-1], 0.05 * peak_val)

        # Inverting gate with Miller feedthrough kicks and wide 4 ns pulse.
        t_inv = np.linspace(0.0, 8e-9, 8001)
        vin_inv = np.where(
            t_inv < 1e-9,
            0.0,
            np.where(
                t_inv < 1.02e-9,
                3.3 * (t_inv - 1e-9) / 0.02e-9,
                np.where(
                    t_inv < 5e-9,
                    3.3,
                    np.where(
                        t_inv < 5.02e-9, 3.3 * (1.0 - (t_inv - 5e-9) / 0.02e-9), 0.0
                    ),
                ),
            ),
        )
        vout_inv = np.where(
            t_inv < 1e-9,
            3.3,
            np.where(
                t_inv < 1.015e-9,
                3.3 + 0.20 * np.sin(np.pi * (t_inv - 1e-9) / 0.015e-9),
                np.where(
                    t_inv < 5e-9,
                    3.3 * np.exp(-(t_inv - 1.015e-9) / 0.05e-9),
                    np.where(
                        t_inv < 5.015e-9,
                        -0.15 * np.sin(np.pi * (t_inv - 5e-9) / 0.015e-9),
                        3.3 * (1.0 - np.exp(-(t_inv - 5.015e-9) / 0.05e-9)),
                    ),
                ),
            ),
        )
        found_i, fig_i = _synthetic_shown(
            t_inv, vin_inv, vout_inv, level=1.65, inverting=True
        )
        self._assert_panel_window(fig_i, found_i)
        # Rising panel (driven by input fall at 5 ns) shows the -0.15 V kick and
        # stays cropped around the transition rather than spanning 4 ns.
        inv_rise_out = fig_i.panels[0].curves[0]
        self.assertLess(min(inv_rise_out.y), -0.10)
        self.assertGreater(inv_rise_out.y[-1], 0.95 * 3.3)
        self.assertLess(inv_rise_out.x[-1] - inv_rise_out.x[0], 1e-9)
        # Falling panel (driven by input rise at 1 ns) shows the +0.20 V kick and
        # does not stretch to the 5 ns kick.
        inv_fall_out = fig_i.panels[1].curves[0]
        self.assertGreater(max(inv_fall_out.y), 3.45)
        self.assertLess(inv_fall_out.y[-1], 0.05 * 3.3)
        self.assertLess(inv_fall_out.x[-1] - inv_fall_out.x[0], 1e-9)


if __name__ == "__main__":
    unittest.main()
