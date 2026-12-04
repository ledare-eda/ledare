# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""SweptOffset (swept_offset.py), run as its program on an amplifier of
Ledare's own whose offset its circuit gives: two transconductances `_GM`
into `_R`, whose inputs a source sets `_OFFSET` apart. Its outputs differ
by 2 gm R (inp - inn - `_OFFSET`), equal where the inputs differ by
`_OFFSET`, which the sweep's points either side find to the double, as they
are on a line.
"""

from __future__ import annotations

import unittest

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.spec.measurements.figure_pb2 import CurveKind, Figure, Side
from ledare.spec.measurements.framework.measured import measured, shown
from ledare.spec.measurements.library.swept_offset_pb2 import (
    SweptOffsetParameters,
    SweptOffsetResult,
)
from ledare.spec.measurements.protocol import unpack
from ledare.spec.measurements.roles_pb2 import Net, Source

_PDK = pdk_testing.load("gf180mcuD")

_GM = 1e-3
_R = 1e3
_LEVEL = 0.9
_OFFSET = 3e-3


def _amplifier() -> Block:
    """The amplifier, its inputs at `_LEVEL`, which VOS sets `_OFFSET`
    apart: `shifted` that above inn."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VINP", parts.vsource(_LEVEL), p="inp", n="gnd")
    netlist.add("VINN", parts.vsource(_LEVEL), p="inn", n="gnd")
    netlist.add("VOS", parts.vsource(_OFFSET), p="shifted", n="inn")
    netlist.add("GP", parts.vccs(_GM), p="gnd", n="outp", cp="inp", cn="shifted")
    netlist.add("GN", parts.vccs(_GM), p="gnd", n="outn", cp="shifted", cn="inp")
    netlist.add("RP", parts.resistor(_R), a="outp", b="gnd")
    netlist.add("RN", parts.resistor(_R), a="outn", b="gnd")
    return netlist.build("amplifier", [ground("gnd")])


def _parameters(span: float, step: float) -> SweptOffsetParameters:
    return SweptOffsetParameters(
        source=Source(name="VINP"),
        positive_output=Net(name="outp"),
        negative_output=Net(name="outn"),
        span=Quantity(value=span, unit="V"),
        step=Quantity(value=step, unit="V"),
    )


def _offset(span: float, step: float) -> SweptOffsetResult:
    """The offset that a sweep `span` either way in steps of `step` finds."""
    return unpack(
        measured("swept_offset", _parameters(span, step), _amplifier(), _PDK),
        SweptOffsetResult,
    )


def _shown(span: float, step: float) -> tuple[SweptOffsetResult, Figure]:
    """The result and figure of a sweep `span` either way in steps of `step`."""
    packed, figure = shown("swept_offset", _parameters(span, step), _amplifier(), _PDK)
    return unpack(packed, SweptOffsetResult), figure


class SweptOffsetTest(unittest.TestCase):
    def test_the_offset_is_where_the_outputs_are_equal(self) -> None:
        found = _offset(50e-3, 5e-3)
        self.assertEqual(found.offset.unit, "V")
        self.assertAlmostEqual(value_in(found.offset, "V"), _OFFSET, places=12)

    def test_an_offset_beyond_the_sweep_is_unset(self) -> None:
        self.assertFalse(_offset(2e-3, 1e-3).HasField("offset"))

    def test_it_shows_the_sweep_and_its_offset(self) -> None:
        """The sweep's curve and samples against input difference, the 0 V
        reference, and the offset marker placed on x where it crosses."""
        found, figure = _shown(50e-3, 5e-3)
        self.assertFalse(figure.shared_x)
        (panel,) = figure.panels
        self.assertEqual(
            (panel.x.label, panel.x.unit, panel.x.log),
            ("input difference", "V", False),
        )
        self.assertEqual(
            (panel.y.label, panel.y.unit, panel.y.log),
            ("output difference", "V", False),
        )
        line, samples = panel.curves
        self.assertNotEqual(line.kind, CurveKind.POINTS)
        self.assertEqual(samples.kind, CurveKind.POINTS)
        self.assertEqual(samples.name, "samples")
        self.assertEqual(len(line.x), 21)
        self.assertEqual(list(samples.x), list(line.x))
        self.assertEqual(list(samples.y), list(line.y))
        expected = 2 * _GM * _R * (np.asarray(line.x) - _OFFSET)
        self.assertTrue(np.allclose(line.y, expected, atol=1e-12))
        self.assertEqual(
            [(r.axis, r.value, r.label) for r in panel.references],
            [(Side.Y, 0.0, "0 V")],
        )
        offset = value_in(found.offset, "V")
        (marker,) = panel.markers
        self.assertEqual((marker.x, marker.y, marker.field), (offset, 0.0, "offset"))
        self.assertAlmostEqual(float(np.interp(offset, line.x, line.y)), 0.0, places=12)
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in figure.fields],
            [("offset", 0, Side.X)],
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
        self.assertIn("offset", figure.caption)

    def test_an_unset_offset_gives_a_figure_without_its_marker_or_place(self) -> None:
        found, figure = _shown(2e-3, 1e-3)
        self.assertFalse(found.HasField("offset"))
        (panel,) = figure.panels
        self.assertEqual(len(panel.curves), 2)
        self.assertEqual(len(panel.curves[0].x), 5)
        self.assertEqual(panel.curves[1].name, "samples")
        self.assertEqual(
            [(r.axis, r.value, r.label) for r in panel.references],
            [(Side.Y, 0.0, "0 V")],
        )
        self.assertEqual(list(panel.markers), [])
        self.assertEqual(list(figure.fields), [])

    def test_a_dense_sweep_shows_only_the_two_bracketing_samples_as_points(
        self,
    ) -> None:
        """Above the point-series bound, only the two samples bracketing the
        rising crossing are drawn as discrete points."""
        found, figure = _shown(50e-3, 0.8e-3)
        self.assertTrue(found.HasField("offset"))
        offset = value_in(found.offset, "V")
        self.assertAlmostEqual(offset, _OFFSET, places=12)
        (panel,) = figure.panels
        line, bracketing = panel.curves
        self.assertNotEqual(line.kind, CurveKind.POINTS)
        self.assertGreater(len(line.x), 64)
        self.assertEqual(bracketing.kind, CurveKind.POINTS)
        self.assertEqual(bracketing.name, "bracketing samples")
        self.assertEqual(len(bracketing.x), 2)
        self.assertEqual(len(bracketing.y), 2)
        self.assertLess(bracketing.x[0], offset)
        self.assertGreater(bracketing.x[1], offset)
        self.assertLess(bracketing.y[0], 0.0)
        self.assertGreaterEqual(bracketing.y[1], 0.0)
        index = list(line.x).index(bracketing.x[0])
        self.assertEqual(list(line.x[index : index + 2]), list(bracketing.x))
        self.assertEqual(list(line.y[index : index + 2]), list(bracketing.y))

    def test_a_dense_sweep_with_an_unset_offset_omits_the_point_series(self) -> None:
        """Above the point-series bound with no crossing, only the continuous
        curve is drawn; omitting the point series keeps the view's continuous
        crosshair readout active."""
        found, figure = _shown(2e-3, 25e-6)
        self.assertFalse(found.HasField("offset"))
        (panel,) = figure.panels
        (line,) = panel.curves
        self.assertNotEqual(line.kind, CurveKind.POINTS)
        self.assertGreater(len(line.x), 64)
        self.assertEqual(
            [(r.axis, r.value, r.label) for r in panel.references],
            [(Side.Y, 0.0, "0 V")],
        )
        self.assertEqual(list(panel.markers), [])
        self.assertEqual(list(figure.fields), [])


if __name__ == "__main__":
    unittest.main()
