# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""AmplifierSwing (amplifier_swing.py) by itself: its plan, a DC sweep of the
swept source about its value in the fixture, the common mode; and its
extraction, on a transfer curve of its own whose swing is known exactly;
and its figure of that curve, whose markers are its result's figures.

The curve's input steps are 1/1024 V, and its outputs are sums of such
steps times powers of two, so that every value, and the gradient that the
type takes of them, is exact in floating point: a gain of 32 V/V within
16 steps of the common mode, 8 V/V for 32 steps beyond, and flat after. Its
gain is at least half its peak, 16 V/V, at the middle's points and at its
two ends, where the gradient is the mean of 32 and 8, and nowhere else: so
its swing is the middle's outputs, exactly 0.5 V either side of where it
crosses the common mode.
"""

from __future__ import annotations

import unittest

import numpy as np

from blocks.ota.measurements.amplifier_swing import AmplifierSwing
from blocks.ota.measurements.amplifier_swing_pb2 import AmplifierSwingParameters
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Netlist, ground
from ledare.spec.measurements import figure, protocol_pb2
from ledare.spec.measurements.framework.decode import fixture_view
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.measurement_type import Dc, Fixture, Result, Results
from ledare.spec.measurements.roles_pb2 import Net, Source

# The swept source's DC value, the common mode, and the output where the
# curve crosses it.
_COMMON_MODE = 1.5
_MIDDLE = 1.25

# The sweep's step, and its span in steps either way; and the sweep that
# they plan.
_STEP = 1 / 1024
_STEPS = 256
_SWEEP = Dc("VIN", _COMMON_MODE - _STEPS * _STEP, _COMMON_MODE + _STEPS * _STEP, _STEP)


def _fixture() -> Fixture:
    """An amplifier whose input, inp, VIN holds at the common mode."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VIN", parts.vsource(_COMMON_MODE), p="inp", n="gnd")
    netlist.add("G1", parts.vccs(1e-3), p="gnd", n="out", cp="inp", cn="gnd")
    netlist.add("R1", parts.resistor(1e3), a="out", b="gnd")
    return Fixture(
        fixture_view(fixture_proto(netlist.build("amplifier", [ground("gnd")])))
    )


def _parameters() -> AmplifierSwingParameters:
    return AmplifierSwingParameters(
        source=Source(name="VIN"),
        output=Net(name="out"),
        span=Quantity(value=_STEPS * _STEP, unit="V"),
        step=Quantity(value=_STEP, unit="V"),
    )


def _difference() -> np.ndarray:
    """The sweep's inputs less the common mode, `_STEPS` steps either way."""
    return np.arange(-_STEPS, _STEPS + 1) * _STEP


def _swept(output: np.ndarray) -> Results:
    """The results of the plan's sweep, whose output is `output`."""
    analysis_result = protocol_pb2.AnalysisResult(
        sweep=protocol_pb2.Series(real=(_COMMON_MODE + _difference()).tolist()),
        voltages=[
            protocol_pb2.Named(
                name="out", values=protocol_pb2.Series(real=output.tolist())
            )
        ],
        ground="gnd",
    )
    return Results(sessions=((Result(analysis_result),),))


def _saturating() -> np.ndarray:
    """The curve: 32 V/V within 16 steps of the common mode, 8 V/V for 32
    steps beyond, and flat after."""
    steps = np.arange(-_STEPS, _STEPS + 1)
    inner = np.clip(steps, -16, 16)
    outer = np.clip(steps, -48, 48) - inner
    return _MIDDLE + (32 * inner + 8 * outer) * _STEP


class AmplifierSwingTest(unittest.TestCase):
    def test_its_plan_sweeps_about_the_common_mode(self) -> None:
        planned = AmplifierSwing().plan(_parameters(), _fixture())
        self.assertEqual(planned.analyses, (_SWEEP,))

    def test_its_swing_is_where_the_gain_is_half_its_peak(self) -> None:
        output = _saturating()
        found = AmplifierSwing().extract(_parameters(), _fixture(), _swept(output))
        self.assertEqual(list(found.difference), _difference().tolist())
        self.assertEqual(list(found.output), output.tolist())
        self.assertEqual((found.high.unit, found.low.unit), ("V", "V"))
        self.assertEqual(value_in(found.high, "V"), _MIDDLE + 0.5)
        self.assertEqual(value_in(found.low, "V"), _MIDDLE - 0.5)
        # Its rails, which it reaches with too little gain, are beyond it.
        self.assertEqual((output.max(), output.min()), (_MIDDLE + 0.75, _MIDDLE - 0.75))

    def test_it_shows_the_gain_against_the_output_and_its_half_peak(self) -> None:
        output = _saturating()
        results = _swept(output)
        found = AmplifierSwing().extract(_parameters(), _fixture(), results)
        shown = AmplifierSwing().show(_parameters(), _fixture(), results, found)
        figure.check(shown, found, "AmplifierSwing")
        (panel,) = shown.panels
        self.assertEqual((panel.x.unit, panel.y.unit), ("V", "V/V"))
        (curve,) = panel.curves
        self.assertEqual(list(curve.x), output.tolist())
        self.assertEqual(max(curve.y), 32.0)
        (half,) = panel.references
        self.assertEqual((half.value, half.label), (16.0, "half the peak gain"))

        # Each end's marker on its retained sample, at that sample's gain,
        # never on the half-peak line, which its sample stands above.
        def gain_at(value: float) -> float:
            return curve.y[list(curve.x).index(value)]

        low, high = value_in(found.low, "V"), value_in(found.high, "V")
        self.assertEqual(
            [(m.x, m.y, m.field) for m in panel.markers],
            [(low, gain_at(low), "low"), (high, gain_at(high), "high")],
        )
        for marker in panel.markers:
            self.assertGreaterEqual(marker.y, 16.0)
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in shown.fields],
            [("low", 0, figure.Side.X), ("high", 0, figure.Side.X)],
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
        self.assertEqual(quantities - {f.field for f in shown.fields}, set())

    def test_a_curve_that_never_leaves_its_band_swings_to_the_sweep_s_ends(
        self,
    ) -> None:
        # A gain of 2 V/V everywhere: every point amplifies, so the swing is
        # the curve's ends, which only a wider span would find beyond.
        output = _MIDDLE + 2 * _difference()
        found = AmplifierSwing().extract(_parameters(), _fixture(), _swept(output))
        self.assertEqual(value_in(found.high, "V"), _MIDDLE + 0.5)
        self.assertEqual(value_in(found.low, "V"), _MIDDLE - 0.5)
        self.assertEqual(list(found.output), output.tolist())


if __name__ == "__main__":
    unittest.main()
