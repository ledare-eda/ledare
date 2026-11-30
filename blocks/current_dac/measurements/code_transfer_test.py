# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""CodeTransfer (code_transfer.py): its arithmetic, the transfer of the
codes' currents, endpoint DNL and INL, gain error and offset, signed and
in fitted LSB; and its plan, an operating point a code, its controls driven
at the code's levels, on a fixture of its own with the DAC's roles."""

from __future__ import annotations

import unittest

import numpy as np

from blocks.current_dac.measurements.code_transfer import (
    CodeTransfer,
    levels,
    transfer_curve,
)
from blocks.current_dac.measurements.code_transfer_pb2 import (
    CodeTransferParameters,
    TransferCurve,
)
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.spec.measurements import figure, protocol_pb2
from ledare.spec.measurements.figure_pb2 import CurveKind
from ledare.spec.measurements.framework.decode import fixture_view
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Op,
    Result,
    Results,
    RoleError,
)
from ledare.spec.measurements.roles_pb2 import Net, Source

_REFERENCE_A = 5e-6
_SUPPLY_V = 3.3
_CONTROLS = ("VA", "VAN", "VB", "VBN", "VC", "VCN")


def _curve(differential_lsb: np.ndarray) -> TransferCurve:
    return transfer_curve(
        outp_a=(4 + differential_lsb) * _REFERENCE_A,
        outn_a=(4 - differential_lsb) * _REFERENCE_A,
        input_voltage_v=np.full(8, 0.7),
        supply_current_a=np.zeros(8),
        reference_a=_REFERENCE_A,
    )


def _weighted(msb: float) -> TransferCurve:
    codes = np.arange(8)
    positive = (codes & 1) + 2 * ((codes >> 1) & 1) + msb * ((codes >> 2) & 1)
    negative = 1 + 1 + 2 + msb - positive
    return transfer_curve(
        outp_a=positive * _REFERENCE_A,
        outn_a=negative * _REFERENCE_A,
        input_voltage_v=np.full(8, 0.7),
        supply_current_a=np.zeros(8),
        reference_a=_REFERENCE_A,
    )


def _linearity(curve: TransferCurve) -> dict[str, float]:
    """The curve's signed errors by name, in LSB."""
    return {name: value_in(q, "LSB") for name, q in curve.linearity.items()}


def _fixture() -> Fixture:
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
    block: Block = netlist.build("fixture", [ground("gnd")])
    return Fixture(fixture_view(fixture_proto(block)))


def _parameters(controls: tuple[str, ...] = _CONTROLS) -> CodeTransferParameters:
    return CodeTransferParameters(
        controls=[Source(name=name) for name in controls],
        supply=Source(name="VDD"),
        outp=Source(name="AP"),
        outn=Source(name="AN"),
        input=Net(name="ibias"),
        reference=Quantity(value=_REFERENCE_A, unit="A"),
    )


class TransferCurveTest(unittest.TestCase):
    def test_ideal_array_and_affine_gain_and_offset(self) -> None:
        """Fitting removes gain/offset from INL, while absolute checks retain them."""
        ideal = _curve(np.arange(8, dtype=float) - 4)
        shifted = _curve(1.1 * np.arange(8, dtype=float) - 4 + 0.2)
        for curve in (ideal, shifted):
            np.testing.assert_allclose(
                [value_in(q, "LSB") for q in curve.dnl], np.zeros(7), atol=1e-14
            )
            np.testing.assert_allclose(
                [value_in(q, "LSB") for q in curve.inl], np.zeros(8), atol=1e-14
            )
            np.testing.assert_allclose(
                [value_in(i, "A") for i in curve.current_budget], 9 * _REFERENCE_A
            )
        self.assertAlmostEqual(value_in(ideal.lsb, "A"), 2 * _REFERENCE_A)
        self.assertAlmostEqual(value_in(ideal.gain_error, "1"), 0)
        self.assertAlmostEqual(value_in(ideal.offset, "LSB"), 0)
        self.assertAlmostEqual(value_in(shifted.gain_error, "1"), 0.1)
        self.assertAlmostEqual(value_in(shifted.offset, "LSB"), 0.2)

    def test_weighted_msb_error_is_signed_and_normalized_by_seven_steps(self) -> None:
        """A +0.7-unit MSB gives one large positive DNL and six negative ones."""
        curve = _weighted(4.7)
        np.testing.assert_allclose(
            [value_in(q, "LSB") for q in curve.dnl],
            np.array([-1, -1, -1, 6, -1, -1, -1]) / 11,
            atol=1e-14,
        )
        np.testing.assert_allclose(
            [value_in(q, "LSB") for q in curve.inl],
            np.array([0, -1, -2, -3, 3, 2, 1, 0]) / 11,
            atol=1e-14,
        )
        self.assertAlmostEqual(value_in(curve.gain_error, "1"), 0.1)
        self.assertAlmostEqual(value_in(curve.offset, "LSB"), -0.35)
        linearity = _linearity(curve)
        self.assertAlmostEqual(linearity["dnl_3_4"], 6 / 11)
        self.assertAlmostEqual(linearity["inl_3"], -3 / 11)
        self.assertAlmostEqual(linearity["inl_4"], 3 / 11)
        # Every step's DNL, and the INL but of the endpoint line's own
        # codes, 0 in every realization.
        self.assertEqual(
            sorted(linearity),
            [f"dnl_{code}_{code + 1}" for code in range(7)]
            + [f"inl_{code}" for code in range(1, 7)],
        )

    def test_signed_code_errors_keep_the_odd_part_of_a_gradient(self) -> None:
        """Differentiate each code before selecting its absolute worst value."""
        step = 1e-3
        positive = _linearity(_weighted(4 + step))
        negative = _linearity(_weighted(4 - step))
        slopes = {key: (positive[key] - negative[key]) / (2 * step) for key in positive}
        self.assertAlmostEqual(slopes["dnl_3_4"], 6 / 7, delta=1e-7)
        self.assertAlmostEqual(slopes["dnl_0_1"], -1 / 7, delta=1e-7)
        self.assertAlmostEqual(slopes["inl_3"], -3 / 7, delta=1e-7)
        self.assertAlmostEqual(slopes["inl_4"], 3 / 7, delta=1e-7)

    def test_a_reversed_transfer_cannot_report_valid_linearity(self) -> None:
        with self.assertRaisesRegex(ValueError, "positive"):
            _curve(4 - np.arange(8, dtype=float))


class PlanTest(unittest.TestCase):
    def test_a_codes_controls_are_its_bits_and_their_complements(self) -> None:
        """Each bit's true control at the level where the code sets it,
        its complement at the other, from the least significant bit."""
        self.assertEqual(levels(5, 6, 3.0), [3.0, 0.0, 0.0, 3.0, 3.0, 0.0])
        self.assertEqual(levels(0, 6, 3.0), [0.0, 3.0, 0.0, 3.0, 0.0, 3.0])

    def test_an_operating_point_a_code_its_controls_driven(self) -> None:
        simulations = CodeTransfer().plan(_parameters(), _fixture())
        self.assertEqual(len(simulations), 8)
        for code, simulation in enumerate(simulations):
            with self.subTest(code=code):
                self.assertEqual([type(a) for a in simulation.analyses], [Op])
                self.assertEqual(
                    [(drive.source, drive.value.dc) for drive in simulation.drives],
                    list(zip(_CONTROLS, levels(code, 6, _SUPPLY_V))),
                )

    def test_its_roles_are_refused_where_the_fixture_lacks_them(self) -> None:
        with self.assertRaisesRegex(RoleError, "in pairs"):
            CodeTransfer().plan(_parameters(_CONTROLS[:5]), _fixture())
        with self.assertRaisesRegex(RoleError, "no voltage source 'VD'"):
            CodeTransfer().plan(_parameters((*_CONTROLS[:5], "VD")), _fixture())


def _results(
    outp_a: np.ndarray,
    outn_a: np.ndarray,
    input_voltage_v: np.ndarray,
    supply_current_a: np.ndarray,
) -> Results:
    """One operating point per code with the ammeter, supply and input
    vectors that `CodeTransfer.extract` and `show` read."""
    sessions = []
    for outp, outn, vin, isup in zip(
        outp_a, outn_a, input_voltage_v, supply_current_a, strict=True
    ):
        analysis_result = protocol_pb2.AnalysisResult(
            sweep=protocol_pb2.Series(real=[0.0]),
            voltages=[
                protocol_pb2.Named(
                    name="ibias", values=protocol_pb2.Series(real=[float(vin)])
                )
            ],
            currents=[
                protocol_pb2.Named(
                    name="AP", values=protocol_pb2.Series(real=[float(outp)])
                ),
                protocol_pb2.Named(
                    name="AN", values=protocol_pb2.Series(real=[float(outn)])
                ),
                protocol_pb2.Named(
                    name="VDD", values=protocol_pb2.Series(real=[float(-isup)])
                ),
            ],
            ground="gnd",
        )
        sessions.append((Result(analysis_result),))
    return Results(sessions=tuple(sessions))


class ShowTest(unittest.TestCase):
    def test_it_shows_four_panels_agreeing_with_extract(self) -> None:
        """On a transfer whose DNL and INL are known exactly, the figure's
        four panels, discrete series, endpoint fit and LSB marker agree with
        `extract`, and `figure.check` accepts it."""
        msb = 4.7
        codes = np.arange(8)
        positive = (codes & 1) + 2 * ((codes >> 1) & 1) + msb * ((codes >> 2) & 1)
        negative = 1 + 1 + 2 + msb - positive
        outp_a = positive * _REFERENCE_A
        outn_a = negative * _REFERENCE_A
        input_v = 0.65 + 0.01 * codes
        supply_a = 1e-6 * np.ones(8)
        results = _results(outp_a, outn_a, input_v, supply_a)
        parameters = _parameters()
        fixture = _fixture()

        found = CodeTransfer().extract(parameters, fixture, results)
        shown = CodeTransfer().show(parameters, fixture, results, found)
        figure.check(shown, found, "CodeTransfer")

        self.assertTrue(shown.shared_x)
        self.assertEqual(len(shown.panels), 4)
        self.assertEqual(
            [(p.x.label, p.x.unit, p.y.label, p.y.unit) for p in shown.panels],
            [
                ("code", "1", "differential current", "A"),
                ("code", "1", "linearity", "LSB"),
                ("code", "1", "static current", "A"),
                ("code", "1", "reference input voltage", "V"),
            ],
        )

        # Panel 0: discrete differential current, continuous endpoint fit, LSB marker.
        p0 = shown.panels[0]
        self.assertEqual(
            [(c.name, c.kind) for c in p0.curves],
            [
                ("differential current", CurveKind.POINTS),
                ("endpoint fit", CurveKind.CURVE_KIND_UNSPECIFIED),
            ],
        )
        np.testing.assert_allclose(p0.curves[0].x, codes)
        np.testing.assert_allclose(p0.curves[0].y, outp_a - outn_a)
        np.testing.assert_allclose(p0.curves[1].x, [0.0, 7.0])
        np.testing.assert_allclose(
            p0.curves[1].y, [outp_a[0] - outn_a[0], outp_a[-1] - outn_a[-1]]
        )
        (lsb_marker,) = p0.markers
        self.assertEqual((lsb_marker.field, lsb_marker.label), ("lsb", "LSB"))
        self.assertAlmostEqual(lsb_marker.x, 3.5)
        self.assertAlmostEqual(lsb_marker.value, value_in(found.lsb, "A"), places=15)
        self.assertEqual(lsb_marker.unit, "A")

        # Panel 1: DNL at half-steps k+0.5 and INL at integer codes, with 0 LSB reference.
        p1 = shown.panels[1]
        self.assertEqual(
            [(c.name, c.kind) for c in p1.curves],
            [("DNL", CurveKind.POINTS), ("INL", CurveKind.POINTS)],
        )
        np.testing.assert_allclose(p1.curves[0].x, np.arange(7) + 0.5)
        np.testing.assert_allclose(
            p1.curves[0].y, [value_in(q, "LSB") for q in found.dnl]
        )
        np.testing.assert_allclose(p1.curves[1].x, codes)
        np.testing.assert_allclose(
            p1.curves[1].y, [value_in(q, "LSB") for q in found.inl]
        )
        (zero_ref,) = p1.references
        self.assertEqual(
            (zero_ref.axis, zero_ref.value, zero_ref.label),
            (figure.Side.Y, 0.0, "0 LSB"),
        )

        # Panel 2: static current budget; Panel 3: reference input voltage.
        p2, p3 = shown.panels[2], shown.panels[3]
        self.assertEqual(p2.curves[0].kind, CurveKind.POINTS)
        np.testing.assert_allclose(
            p2.curves[0].y, [value_in(q, "A") for q in found.current_budget]
        )
        self.assertEqual(p3.curves[0].kind, CurveKind.POINTS)
        np.testing.assert_allclose(
            p3.curves[0].y, [value_in(q, "V") for q in found.input_voltage]
        )

        # Collection places and member markers agree with extract.
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in shown.fields],
            [
                ("linearity", 1, figure.Side.Y),
                ("dnl", 1, figure.Side.Y),
                ("inl", 1, figure.Side.Y),
                ("current_budget", 2, figure.Side.Y),
                ("input_voltage", 3, figure.Side.Y),
            ],
        )
        lin_markers = {
            m.key: (m.x, m.y, m.label) for m in p1.markers if m.field == "linearity"
        }
        self.assertEqual(len(p1.markers), len(found.linearity))
        self.assertEqual(sorted(lin_markers), sorted(found.linearity))
        for key, q in found.linearity.items():
            x_pos, y_val, label = lin_markers[key]
            self.assertEqual(label, key)
            self.assertAlmostEqual(y_val, value_in(q, "LSB"), places=15)
            if key.startswith("dnl_"):
                k = int(key.split("_")[1])
                self.assertEqual(x_pos, k + 0.5)
            else:
                k = int(key.split("_")[1])
                self.assertEqual(x_pos, float(k))
        self.assertEqual(
            [(m.field, m.key, m.x) for m in p2.markers],
            [("current_budget", str(k), float(k)) for k in range(8)],
        )
        np.testing.assert_allclose(
            [m.y for m in p2.markers],
            [value_in(q, "A") for q in found.current_budget],
        )
        self.assertEqual(
            [(m.field, m.key, m.x) for m in p3.markers],
            [("input_voltage", str(k), float(k)) for k in range(8)],
        )
        np.testing.assert_allclose(
            [m.y for m in p3.markers],
            [value_in(q, "V") for q in found.input_voltage],
        )

        # Every quantity field of TransferCurve (singular and collection) is
        # placed or explicitly listed here with why not.
        unplaced = {
            "lsb": "slope of the endpoint line, shown as a marker value on panel 0",
            "gain_error": "fractional slope error against 2*reference, no position on these axes",
            "offset": "code 0 departure from -8*reference in nominal LSB, no position on these axes",
        }
        descriptor = found.DESCRIPTOR
        assert descriptor is not None
        quantities = set()
        for f in descriptor.fields:
            if f.message_type is None:
                continue
            if f.message_type.GetOptions().map_entry:
                val = f.message_type.fields_by_name.get("value")
                if (
                    val is not None
                    and val.message_type is not None
                    and val.message_type.full_name == "ledare.Quantity"
                ):
                    quantities.add(f.name)
            elif f.message_type.full_name == "ledare.Quantity":
                quantities.add(f.name)
        self.assertEqual(quantities - {f.field for f in shown.fields}, set(unplaced))


if __name__ == "__main__":
    unittest.main()
