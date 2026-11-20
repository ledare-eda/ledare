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
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.sim.simulator import Op
from ledare.spec.conditions import nominal
from ledare.spec.measurements.measurement_type import Fixture, RoleError
from ledare.spec.measurements.roles_pb2 import Net, Source

_REFERENCE_A = 5e-6
# The nominal condition, which a plan is given and reads nothing of.
(_CONDITION,) = nominal.resolve(pdk_lib.load("gf180mcuD"))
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
    return Fixture(block)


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
        simulations = CodeTransfer().plan(_parameters(), _fixture(), _CONDITION)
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
            CodeTransfer().plan(_parameters(_CONTROLS[:5]), _fixture(), _CONDITION)
        with self.assertRaisesRegex(RoleError, "no element 'VD'"):
            CodeTransfer().plan(
                _parameters((*_CONTROLS[:5], "VD")), _fixture(), _CONDITION
            )


if __name__ == "__main__":
    unittest.main()
