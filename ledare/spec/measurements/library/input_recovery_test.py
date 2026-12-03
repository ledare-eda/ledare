# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""InputRecovery (input_recovery.py), run as its program on a fixture of
Ledare's own whose figures its circuit gives: each output half its input,
through two resistors, beside a divider of two equal resistors of the
PDK's, a block under test whose middle a probe reads. The outputs differ
by half the inputs' difference, so that the recovery is half the small
input in the fixture as it stands; a test that offsets a source or moves
a tap says what it then is.
"""

from __future__ import annotations

import math
import unittest

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.spec.measurements.figure_pb2 import Curve, Side
from ledare.spec.measurements.framework.measured import divider, measured, shown
from ledare.spec.measurements.library.input_recovery_pb2 import (
    InputRecoveryParameters,
    InputRecoveryResult,
)
from ledare.spec.measurements.protocol import unpack
from ledare.spec.measurements.roles_pb2 import Net, Probe, Source

_PDK = pdk_testing.load("gf180mcuD")

_R = 1e3
_LEVEL = 0.9
_PERIOD = 1e-6
_LARGE = 0.4
_SMALL = 0.01
_EDGE = _PERIOD * 0.02


def _resistive(dc_offset: float = 0.0) -> Block:
    """Each output half its input, VINP at `_LEVEL + dc_offset` and VINN at
    `_LEVEL`, of 0.5 V of AC each, 180 degrees apart, which the transient
    keeps; and the divider between inp and ground."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VINP", parts.vsource(_LEVEL + dc_offset, ac=0.5), p="inp", n="gnd")
    netlist.add(
        "VINN",
        parts.vsource(_LEVEL, ac=0.5, ac_phase_degrees=180),
        p="inn",
        n="gnd",
    )
    for side in ("p", "n"):
        netlist.add(f"RA{side}", parts.resistor(_R), a=f"in{side}", b=f"out{side}")
        netlist.add(f"RB{side}", parts.resistor(_R), a=f"out{side}", b="gnd")
    netlist.add("DUT", divider(_PDK), top="inp", bottom="gnd")
    return netlist.build("resistive", [ground("gnd")])


def _zero_differential() -> Block:
    """Both outputs tied through equal resistors to the inputs' midpoint so
    the differential output is identically zero over the transient."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VINP", parts.vsource(_LEVEL, ac=0.5), p="inp", n="gnd")
    netlist.add(
        "VINN",
        parts.vsource(_LEVEL, ac=0.5, ac_phase_degrees=180),
        p="inn",
        n="gnd",
    )
    netlist.add("RINP", parts.resistor(_R), a="inp", b="cm")
    netlist.add("RINN", parts.resistor(_R), a="inn", b="cm")
    netlist.add("ROUTP", parts.resistor(_R), a="cm", b="outp")
    netlist.add("ROUTN", parts.resistor(_R), a="cm", b="outn")
    return netlist.build("zero_differential", [ground("gnd")])


def _parameters(
    *,
    nodes: tuple[str, ...] = (),
    probes: tuple[str, ...] = (),
    positive_output: str = "outp",
    negative_output: str = "outn",
    small: float = _SMALL,
) -> InputRecoveryParameters:
    return InputRecoveryParameters(
        positive_source=Source(name="VINP"),
        negative_source=Source(name="VINN"),
        positive_output=Net(name=positive_output),
        negative_output=Net(name=negative_output),
        period=Quantity(value=_PERIOD, unit="s"),
        large=Quantity(value=_LARGE, unit="V"),
        small=Quantity(value=small, unit="V"),
        edge=Quantity(value=_EDGE, unit="s"),
        nodes=[Net(name=name) for name in nodes],
        probes=[Probe(name=name) for name in probes],
    )


def _finite_runs(curve: Curve) -> list[tuple[np.ndarray, np.ndarray]]:
    """Splits `curve` at non-finite samples into finite `(x, y)` runs."""
    xs = np.asarray(curve.x, dtype=float)
    ys = np.asarray(curve.y, dtype=float)
    finite = np.isfinite(xs) & np.isfinite(ys)
    runs: list[tuple[np.ndarray, np.ndarray]] = []
    start: int | None = None
    for i, ok in enumerate(finite):
        if ok and start is None:
            start = i
        elif not ok and start is not None:
            runs.append((xs[start:i], ys[start:i]))
            start = None
    if start is not None:
        runs.append((xs[start:], ys[start:]))
    return runs


def _curve_y_at(curve: Curve, at_x: float) -> float:
    """Linearly interpolated y of `curve` at `at_x` within the unique finite
    run that contains `at_x`."""
    matching = [(xs, ys) for xs, ys in _finite_runs(curve) if xs[0] <= at_x <= xs[-1]]
    assert len(matching) == 1, f"expected one run covering {at_x}, got {len(matching)}"
    xs, ys = matching[0]
    return float(np.interp(at_x, xs, ys))


def _result_quantity_fields() -> set[str]:
    """Every singular or map `ledare.Quantity` field of `InputRecoveryResult`."""
    descriptor = InputRecoveryResult.DESCRIPTOR
    assert descriptor is not None
    found: set[str] = set()
    for field in descriptor.fields:
        if field.message_type is None:
            continue
        if field.message_type.GetOptions().map_entry:
            val = field.message_type.fields_by_name["value"]
            if (
                val.message_type is not None
                and val.message_type.full_name == "ledare.Quantity"
            ):
                found.add(field.name)
        elif field.message_type.full_name == "ledare.Quantity":
            found.add(field.name)
    return found


class InputRecoveryTest(unittest.TestCase):
    def test_the_recovery_and_the_nodes_ranges(self) -> None:
        """Half the small input; inp from half the large input below the
        common mode to as much above, and the divider's middle half of
        that, within a percent."""
        parameters = _parameters(nodes=("inp",), probes=("DUT.mid",))
        found = unpack(
            measured("input_recovery", parameters, _resistive(), _PDK),
            InputRecoveryResult,
        )
        self.assertEqual(found.recovery.unit, "V")
        self.assertAlmostEqual(value_in(found.recovery, "V"), _SMALL / 2, places=9)
        self.assertEqual(sorted(found.least), ["inp", "mid"])
        low, high = _LEVEL - _LARGE / 2, _LEVEL + _LARGE / 2
        self.assertAlmostEqual(value_in(found.least["inp"], "V"), low, places=9)
        self.assertAlmostEqual(value_in(found.greatest["inp"], "V"), high, places=9)
        self.assertAlmostEqual(
            value_in(found.least["mid"], "V") / (low / 2), 1, delta=0.01
        )
        self.assertAlmostEqual(
            value_in(found.greatest["mid"], "V") / (high / 2), 1, delta=0.01
        )

    def test_show_with_nodes_and_probes_places_every_quantity_and_matches_extract(
        self,
    ) -> None:
        """Three shared-time panels, all result quantities placed (singular
        and both maps), curves matching what `extract` read, and every marker
        on its curve matching `extract` member by member."""
        parameters = _parameters(nodes=("inp",), probes=("DUT.mid",))
        packed, figure = shown("input_recovery", parameters, _resistive(), _PDK)
        found = unpack(packed, InputRecoveryResult)

        self.assertTrue(figure.shared_x)
        self.assertEqual(len(figure.panels), 3)
        in_panel, out_panel, node_panel = figure.panels
        for panel in figure.panels:
            self.assertEqual(
                (panel.x.label, panel.x.unit, panel.x.log), ("time", "s", False)
            )
        self.assertEqual(
            (in_panel.y.label, in_panel.y.unit, in_panel.y.log),
            ("input difference", "V", False),
        )
        self.assertEqual(
            (out_panel.y.label, out_panel.y.unit, out_panel.y.log),
            ("output in small input's direction", "V", False),
        )
        self.assertEqual(
            (node_panel.y.label, node_panel.y.unit, node_panel.y.log),
            ("node voltage", "V", False),
        )

        # Panel 0: the driven input difference, at its plateaus and its two ends.
        (in_curve,) = in_panel.curves
        self.assertEqual(in_curve.name, "input difference")
        self.assertEqual(in_curve.x[0], 0.0)
        self.assertAlmostEqual(in_curve.x[-1], 6.0 * _PERIOD, places=15)
        self.assertAlmostEqual(_curve_y_at(in_curve, 1.5 * _PERIOD), _LARGE, places=12)
        self.assertAlmostEqual(_curve_y_at(in_curve, 2.5 * _PERIOD), -_SMALL, places=12)
        self.assertAlmostEqual(_curve_y_at(in_curve, 4.5 * _PERIOD), -_LARGE, places=12)
        self.assertAlmostEqual(_curve_y_at(in_curve, 5.5 * _PERIOD), _SMALL, places=12)
        self.assertEqual(
            [(r.axis, r.value, r.label) for r in in_panel.references],
            [(Side.Y, 0.0, "0 V")],
        )

        # Panel 1: signed output difference split at 4 periods, 0 V reference,
        # both readings marked on the curve, recovery placed on y.
        (out_curve,) = out_panel.curves
        runs = _finite_runs(out_curve)
        self.assertEqual(len(runs), 2)
        self.assertEqual(runs[0][0][0], 0.0)
        self.assertAlmostEqual(runs[0][0][-1], 4.0 * _PERIOD, places=15)
        self.assertAlmostEqual(runs[1][0][0], 4.0 * _PERIOD, places=15)
        self.assertAlmostEqual(runs[1][0][-1], 6.0 * _PERIOD, places=15)
        # During +large (1.5T) and -large (4.5T) the signed output goes to -large / 2.
        self.assertAlmostEqual(
            _curve_y_at(out_curve, 1.5 * _PERIOD), -_LARGE / 2, places=9
        )
        self.assertAlmostEqual(
            _curve_y_at(out_curve, 4.5 * _PERIOD), -_LARGE / 2, places=9
        )
        self.assertEqual(
            [(r.axis, r.value, r.label) for r in out_panel.references],
            [(Side.Y, 0.0, "0 V")],
        )
        self.assertEqual(len(out_panel.markers), 2)
        rec_markers = [m for m in out_panel.markers if m.field == "recovery"]
        self.assertEqual(len(rec_markers), 1)
        self.assertAlmostEqual(
            rec_markers[0].y, value_in(found.recovery, "V"), places=12
        )
        self.assertEqual(
            sorted(round(m.x / _PERIOD, 6) for m in out_panel.markers), [2.5, 5.5]
        )
        for mk in out_panel.markers:
            self.assertAlmostEqual(mk.y, _curve_y_at(out_curve, mk.x), places=12)

        # Opening ranges: only the output panel sets `open_y`, framing 0 V and
        # both equal positive readings (+_SMALL / 2) with 50% margin each side;
        # the input and node panels open whole, and no `open_x` is set.
        self.assertFalse(figure.HasField("open_x"))
        for panel in figure.panels:
            self.assertFalse(panel.HasField("open_x"))
        self.assertFalse(in_panel.HasField("open_y"))
        self.assertFalse(node_panel.HasField("open_y"))
        self.assertTrue(out_panel.HasField("open_y"))
        expected_span = _SMALL / 2
        self.assertAlmostEqual(out_panel.open_y.low, -0.5 * expected_span, places=9)
        self.assertAlmostEqual(out_panel.open_y.high, 1.5 * expected_span, places=9)
        self.assertLess(out_panel.open_y.low, rec_markers[0].y)
        self.assertLess(rec_markers[0].y, out_panel.open_y.high)

        # Panel 2: one curve per node serving both `least` and `greatest`,
        # markers on each node's curve at its true minimum and maximum.
        self.assertEqual(
            [
                (c.name, c.collection, list(c.more_collections), c.key)
                for c in node_panel.curves
            ],
            [
                ("inp", "least", ["greatest"], "inp"),
                ("mid", "least", ["greatest"], "mid"),
            ],
        )
        curves_by_key = {c.key: c for c in node_panel.curves}
        markers_by_field_key = {(m.field, m.key): m for m in node_panel.markers}
        self.assertEqual(
            set(markers_by_field_key),
            {
                ("least", "inp"),
                ("greatest", "inp"),
                ("least", "mid"),
                ("greatest", "mid"),
            },
        )
        for name in ("inp", "mid"):
            node_c = curves_by_key[name]
            least_m = markers_by_field_key[("least", name)]
            greatest_m = markers_by_field_key[("greatest", name)]
            self.assertAlmostEqual(
                least_m.y, value_in(found.least[name], "V"), places=12
            )
            self.assertAlmostEqual(
                greatest_m.y, value_in(found.greatest[name], "V"), places=12
            )
            self.assertAlmostEqual(min(node_c.y), least_m.y, places=12)
            self.assertAlmostEqual(max(node_c.y), greatest_m.y, places=12)
            self.assertAlmostEqual(least_m.y, _curve_y_at(node_c, least_m.x), places=12)
            self.assertAlmostEqual(
                greatest_m.y, _curve_y_at(node_c, greatest_m.x), places=12
            )

        # Every Quantity field of InputRecoveryResult (singular and maps) is placed.
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in figure.fields],
            [
                ("recovery", 1, Side.Y),
                ("least", 2, Side.Y),
                ("greatest", 2, Side.Y),
            ],
        )
        self.assertEqual(
            _result_quantity_fields() - {f.field for f in figure.fields}, set()
        )
        self.assertIn("least and greatest", figure.caption)

    def test_show_without_nodes_or_probes_omits_third_panel_and_map_places(
        self,
    ) -> None:
        """Without `nodes` or `probes`, the figure has two panels and places
        only `recovery`; the empty maps `least` and `greatest` are not placed."""
        parameters = _parameters()
        packed, figure = shown("input_recovery", parameters, _resistive(), _PDK)
        found = unpack(packed, InputRecoveryResult)
        self.assertEqual(dict(found.least), {})
        self.assertEqual(dict(found.greatest), {})
        self.assertTrue(figure.shared_x)
        self.assertEqual(len(figure.panels), 2)
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in figure.fields],
            [("recovery", 1, Side.Y)],
        )
        self.assertNotIn("bottom panel", figure.caption)
        # Only `least` and `greatest` are unplaced because no nodes or probes
        # were requested so both maps are empty.
        self.assertEqual(
            _result_quantity_fields() - {f.field for f in figure.fields},
            {"least", "greatest"},
        )

    def test_show_marks_recovery_at_whichever_small_input_reading_is_smaller(
        self,
    ) -> None:
        """An input DC offset splits the two readings: +2 mV makes the first
        small input (2.5T) smaller, -2 mV makes the last (5.5T) smaller, and
        the `recovery` marker follows the smaller one onto its curve."""
        offset = 2e-3
        for dc_offset, expected_period, other_label, other_period in (
            (offset, 2.5, "last", 5.5),
            (-offset, 5.5, "first", 2.5),
        ):
            with self.subTest(dc_offset=dc_offset):
                packed, figure = shown(
                    "input_recovery",
                    _parameters(),
                    _resistive(dc_offset=dc_offset),
                    _PDK,
                )
                found = unpack(packed, InputRecoveryResult)
                in_panel, out_panel = figure.panels
                (in_curve,) = in_panel.curves
                (out_curve,) = out_panel.curves
                # Driven input difference includes the fixture's DC offset.
                self.assertAlmostEqual(
                    _curve_y_at(in_curve, 0.5 * _PERIOD), dc_offset, places=12
                )
                rec_m = next(m for m in out_panel.markers if m.field == "recovery")
                other_m = next(m for m in out_panel.markers if m.field == "")
                self.assertEqual(out_panel.markers[0].field, "recovery")
                self.assertAlmostEqual(rec_m.x, expected_period * _PERIOD, places=12)
                self.assertAlmostEqual(rec_m.y, (_SMALL - abs(dc_offset)) / 2, places=9)
                self.assertAlmostEqual(
                    rec_m.y, value_in(found.recovery, "V"), places=12
                )
                self.assertAlmostEqual(
                    rec_m.y, _curve_y_at(out_curve, rec_m.x), places=12
                )
                self.assertEqual(other_m.label, other_label)
                self.assertAlmostEqual(other_m.x, other_period * _PERIOD, places=12)
                self.assertAlmostEqual(
                    other_m.y, (_SMALL + abs(dc_offset)) / 2, places=9
                )
                self.assertAlmostEqual(
                    other_m.y, _curve_y_at(out_curve, other_m.x), places=12
                )
                self.assertTrue(any(not math.isfinite(v) for v in out_curve.y))
                # Opening range spans 0 V and both asymmetric positive readings
                # with 50% margin each side.
                hi = (_SMALL + abs(dc_offset)) / 2
                self.assertTrue(out_panel.HasField("open_y"))
                self.assertAlmostEqual(out_panel.open_y.low, -0.5 * hi, places=9)
                self.assertAlmostEqual(out_panel.open_y.high, 1.5 * hi, places=9)
                self.assertLess(out_panel.open_y.low, rec_m.y)
                self.assertLess(rec_m.y, out_panel.open_y.high)
                self.assertLess(out_panel.open_y.low, other_m.y)
                self.assertLess(other_m.y, out_panel.open_y.high)

    def test_show_output_open_y_covers_negative_equal_and_zero_readings(
        self,
    ) -> None:
        """The output panel's `open_y` follows the stated rule (0 V and both
        readings padded by 50% of their span, falling back to `[0, |small|]`
        when both readings are zero) and keeps the judged `recovery` marker
        strictly inside in every case."""
        cases = (
            (
                "one_negative_one_positive",
                _resistive(dc_offset=2.0 * _SMALL),
                _parameters(),
                -_SMALL / 2,
                1.5 * _SMALL,
                -1.5 * _SMALL,
                2.5 * _SMALL,
            ),
            (
                "both_negative_equal",
                _resistive(),
                _parameters(positive_output="outn", negative_output="outp"),
                -_SMALL / 2,
                -_SMALL / 2,
                -0.75 * _SMALL,
                0.25 * _SMALL,
            ),
            (
                "both_negative_asymmetric",
                _resistive(dc_offset=2e-3),
                _parameters(positive_output="outn", negative_output="outp"),
                -(_SMALL + 2e-3) / 2,
                -(_SMALL - 2e-3) / 2,
                -1.5 * ((_SMALL + 2e-3) / 2),
                0.5 * ((_SMALL + 2e-3) / 2),
            ),
            (
                "one_zero_one_positive",
                _resistive(dc_offset=_SMALL),
                _parameters(),
                0.0,
                _SMALL,
                -0.5 * _SMALL,
                1.5 * _SMALL,
            ),
            (
                "both_zero_nonzero_small",
                _zero_differential(),
                _parameters(),
                0.0,
                0.0,
                -0.5 * _SMALL,
                1.5 * _SMALL,
            ),
            (
                "both_zero_zero_small",
                _zero_differential(),
                _parameters(small=0.0),
                0.0,
                0.0,
                -0.5,
                0.5,
            ),
        )
        for name, block, params, exp_rec, exp_other, exp_lo, exp_hi in cases:
            with self.subTest(case=name):
                packed, figure = shown("input_recovery", params, block, _PDK)
                found = unpack(packed, InputRecoveryResult)
                in_panel, out_panel = figure.panels
                self.assertFalse(in_panel.HasField("open_y"))
                self.assertTrue(out_panel.HasField("open_y"))
                self.assertAlmostEqual(value_in(found.recovery, "V"), exp_rec, places=9)
                self.assertAlmostEqual(out_panel.open_y.low, exp_lo, places=9)
                self.assertAlmostEqual(out_panel.open_y.high, exp_hi, places=9)
                rec_m = next(m for m in out_panel.markers if m.field == "recovery")
                other_m = next(m for m in out_panel.markers if m.field == "")
                self.assertEqual(out_panel.markers[0].field, "recovery")
                self.assertAlmostEqual(rec_m.y, exp_rec, places=9)
                self.assertAlmostEqual(other_m.y, exp_other, places=9)
                self.assertLess(out_panel.open_y.low, rec_m.y)
                self.assertLess(rec_m.y, out_panel.open_y.high)
                self.assertLess(out_panel.open_y.low, other_m.y)
                self.assertLess(other_m.y, out_panel.open_y.high)
                self.assertLess(out_panel.open_y.low, 0.0)
                self.assertLess(0.0, out_panel.open_y.high)
                self.assertEqual(
                    _result_quantity_fields() - {f.field for f in figure.fields},
                    {"least", "greatest"},
                )


if __name__ == "__main__":
    unittest.main()
