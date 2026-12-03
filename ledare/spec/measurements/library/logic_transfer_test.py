# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""LogicTransfer (logic_transfer.py), run as its program on gates of
Ledare's own whose transfer curves are lines: an inverting one, its output
`_SUPPLY - _GAIN * vin`, and a non-inverting one, `_GAIN * vin`, each an
ideal voltage-controlled source. Their levels are the lines' ends, their
thresholds where the lines cross the input or half the supply, which the
sweep's points either side find to within the double's rounding, and their
gain the lines' slope.
"""

from __future__ import annotations

import unittest

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.spec.measurements.figure_pb2 import Side
from ledare.spec.measurements.framework.measured import measured, planned, shown
from ledare.spec.measurements.library.logic_transfer_pb2 import (
    LogicTransferParameters,
    LogicTransferResult,
)
from ledare.spec.measurements.protocol import unpack
from ledare.spec.measurements.roles_pb2 import Net, Source

_PDK = pdk_testing.load("gf180mcuD")

_SUPPLY = 1.8
_GAIN = 4.0
_SHIFT = 0.5
# The outputs that cross nothing: one stuck low, below half the supply, and
# one stuck above the sweep's top, so that it never equals the input.
_STUCK_LOW = 0.2
_STUCK_HIGH = 2.0


def _gates() -> Block:
    """The gates, their inputs at VIN, which the sweep moves, and the
    inverting one's output measured from the supply, VDD."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VDD", parts.vsource(_SUPPLY), p="vdd", n="gnd")
    netlist.add("VIN", parts.vsource(0.0), p="in", n="gnd")
    netlist.add("VSHIFT", parts.vsource(_SHIFT), p="shift", n="gnd")
    netlist.add("EI", parts.vcvs(_GAIN), p="inverted", n="vdd", cp="gnd", cn="in")
    netlist.add("EB", parts.vcvs(_GAIN), p="buffered", n="gnd", cp="in", cn="gnd")
    netlist.add("ES", parts.vcvs(_GAIN), p="shifted", n="gnd", cp="in", cn="shift")
    netlist.add("VLOW", parts.vsource(_STUCK_LOW), p="low", n="gnd")
    netlist.add("VHIGH", parts.vsource(_STUCK_HIGH), p="high", n="gnd")
    return netlist.build("gates", [ground("gnd")])


def _parameters(
    output: str, *, inverting: bool, level: float | None = None, points: int = 200
) -> LogicTransferParameters:
    parameters = LogicTransferParameters(
        source=Source(name="VIN"),
        output=Net(name=output),
        supply=Quantity(value=_SUPPLY, unit="V"),
        points=points,
        inverting=inverting,
    )
    if level is not None:
        parameters.level.CopyFrom(Quantity(value=level, unit="V"))
    return parameters


def _transfer(parameters: LogicTransferParameters) -> LogicTransferResult:
    return unpack(
        measured("logic_transfer", parameters, _gates(), _PDK), LogicTransferResult
    )


class LogicTransferTest(unittest.TestCase):
    def test_an_inverting_gate_s_threshold_is_where_its_output_is_its_input(
        self,
    ) -> None:
        found = _transfer(_parameters("inverted", inverting=True))
        self.assertAlmostEqual(value_in(found.high, "V"), _SUPPLY, places=9)
        self.assertAlmostEqual(
            value_in(found.low, "V"), _SUPPLY - _GAIN * _SUPPLY, places=9
        )
        self.assertAlmostEqual(
            value_in(found.threshold, "V"), _SUPPLY / (1 + _GAIN), places=9
        )
        self.assertEqual(found.gain.unit, "V/V")
        self.assertAlmostEqual(value_in(found.gain, "V/V"), _GAIN, places=6)

    def test_a_threshold_at_a_level_is_where_the_output_crosses_it(self) -> None:
        half = _SUPPLY / 2
        inverted = _transfer(_parameters("inverted", inverting=True, level=half))
        self.assertAlmostEqual(
            value_in(inverted.threshold, "V"), (_SUPPLY - half) / _GAIN, places=9
        )
        buffered = _transfer(
            _parameters("buffered", inverting=False, level=half, points=400)
        )
        self.assertAlmostEqual(value_in(buffered.high, "V"), _GAIN * _SUPPLY, places=9)
        self.assertAlmostEqual(value_in(buffered.low, "V"), 0.0, places=9)
        self.assertAlmostEqual(
            value_in(buffered.threshold, "V"), half / _GAIN, places=9
        )
        self.assertAlmostEqual(value_in(buffered.gain, "V/V"), _GAIN, places=6)

    def test_a_threshold_not_crossed_is_unset_and_the_rest_stands(
        self,
    ) -> None:
        # Of a level that the output never crosses, as a spec that reads
        # only the levels reads them.
        stuck = _transfer(_parameters("low", inverting=False, level=_SUPPLY / 2))
        self.assertFalse(stuck.HasField("threshold"))
        self.assertAlmostEqual(value_in(stuck.high, "V"), _STUCK_LOW, places=9)
        self.assertAlmostEqual(value_in(stuck.low, "V"), _STUCK_LOW, places=9)
        self.assertAlmostEqual(value_in(stuck.gain, "V/V"), 0.0, places=9)
        # Of an output that never equals the input.
        above = _transfer(_parameters("high", inverting=True))
        self.assertFalse(above.HasField("threshold"))
        self.assertAlmostEqual(value_in(above.high, "V"), _STUCK_HIGH, places=9)
        self.assertAlmostEqual(value_in(above.low, "V"), _STUCK_HIGH, places=9)
        self.assertAlmostEqual(value_in(above.gain, "V/V"), 0.0, places=9)

    def test_a_sweep_of_no_steps_is_refused(self) -> None:
        response = planned(
            "logic_transfer",
            _parameters("inverted", inverting=True, points=0),
            _gates(),
            _PDK,
        )
        self.assertEqual(response.WhichOneof("outcome"), "error")
        self.assertIn("a sweep to 1.8 V in 0 steps", response.error)

    def test_it_shows_its_transfer_curve_and_gain(self) -> None:
        """Both inverting and non-inverting gates, with and without a
        threshold level: two panels sharing input voltage, all four fields
        placed, markers on the curves matching `extract`."""
        half = _SUPPLY / 2
        cases = [
            ("inverted", True, None, 200),
            ("inverted", True, half, 200),
            ("buffered", False, half, 400),
            ("shifted", False, None, 200),
        ]
        for output, inverting, level, points in cases:
            with self.subTest(output=output, inverting=inverting, level=level):
                packed, figure = shown(
                    "logic_transfer",
                    _parameters(
                        output, inverting=inverting, level=level, points=points
                    ),
                    _gates(),
                    _PDK,
                )
                found = unpack(packed, LogicTransferResult)
                self.assertTrue(figure.shared_x)
                top, bottom = figure.panels
                self.assertEqual(
                    (top.x.label, top.x.unit, top.x.log), ("input", "V", False)
                )
                self.assertEqual(
                    (top.y.label, top.y.unit, top.y.log), ("output", "V", False)
                )
                slope_label = (
                    "−d(output)/d(input)" if inverting else "d(output)/d(input)"
                )
                self.assertEqual(
                    (bottom.y.label, bottom.y.unit, bottom.y.log),
                    (f"gain ({slope_label})", "V/V", False),
                )
                vout_curve = top.curves[0]
                self.assertEqual(vout_curve.name, "output")
                self.assertEqual(len(vout_curve.x), points + 1)
                if level is not None:
                    self.assertEqual(len(top.curves), 1)
                    self.assertEqual(
                        [(r.axis, r.value, r.label) for r in top.references],
                        [(Side.Y, level, "threshold level")],
                    )
                else:
                    self.assertEqual(len(top.curves), 2)
                    self.assertEqual(top.curves[1].name, "output = input")
                    self.assertEqual(
                        list(top.curves[1].x), [vout_curve.x[0], vout_curve.x[-1]]
                    )
                    self.assertEqual(list(top.curves[1].y), list(top.curves[1].x))
                    self.assertEqual(list(top.references), [])
                high_mk, low_mk, thr_mk = top.markers
                high_i, low_i = (0, -1) if inverting else (-1, 0)
                self.assertEqual(
                    (high_mk.x, high_mk.y, high_mk.field),
                    (vout_curve.x[high_i], value_in(found.high, "V"), "high"),
                )
                self.assertEqual(
                    (low_mk.x, low_mk.y, low_mk.field),
                    (vout_curve.x[low_i], value_in(found.low, "V"), "low"),
                )
                threshold = value_in(found.threshold, "V")
                expected_thr_y = level if level is not None else threshold
                self.assertEqual(
                    (thr_mk.x, thr_mk.y, thr_mk.field),
                    (threshold, expected_thr_y, "threshold"),
                )
                self.assertAlmostEqual(
                    float(np.interp(threshold, vout_curve.x, vout_curve.y)),
                    expected_thr_y,
                    places=9,
                )
                (slope_curve,) = bottom.curves
                expected_slopes = np.gradient(vout_curve.y, vout_curve.x)
                if inverting:
                    expected_slopes = -expected_slopes
                self.assertTrue(np.allclose(slope_curve.y, expected_slopes, atol=1e-9))
                (gain_mk,) = bottom.markers
                self.assertEqual(gain_mk.field, "gain")
                self.assertAlmostEqual(gain_mk.y, value_in(found.gain, "V/V"), places=9)
                self.assertAlmostEqual(
                    float(np.interp(gain_mk.x, slope_curve.x, slope_curve.y)),
                    gain_mk.y,
                    places=9,
                )
                self.assertEqual(
                    [(f.field, f.panel, f.axis) for f in figure.fields],
                    [
                        ("high", 0, Side.Y),
                        ("low", 0, Side.Y),
                        ("threshold", 0, Side.X),
                        ("gain", 1, Side.Y),
                    ],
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
                self.assertIn(slope_label, figure.caption)

    def test_an_unset_threshold_gives_a_figure_without_its_marker_or_place(
        self,
    ) -> None:
        cases = [
            ("low", False, _SUPPLY / 2),
            ("high", True, None),
            ("buffered", False, None),
        ]
        for output, inverting, level in cases:
            with self.subTest(output=output, inverting=inverting, level=level):
                packed, figure = shown(
                    "logic_transfer",
                    _parameters(output, inverting=inverting, level=level),
                    _gates(),
                    _PDK,
                )
                found = unpack(packed, LogicTransferResult)
                self.assertFalse(found.HasField("threshold"))
                top, bottom = figure.panels
                self.assertEqual([m.field for m in top.markers], ["high", "low"])
                self.assertEqual([m.field for m in bottom.markers], ["gain"])
                self.assertEqual(
                    [(f.field, f.panel, f.axis) for f in figure.fields],
                    [
                        ("high", 0, Side.Y),
                        ("low", 0, Side.Y),
                        ("gain", 1, Side.Y),
                    ],
                )
                if level is not None:
                    self.assertEqual(len(top.references), 1)
                else:
                    self.assertEqual(len(top.curves), 2)


if __name__ == "__main__":
    unittest.main()
