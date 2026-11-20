"""CodeTransition (code_transition.py): its arithmetic, an update's error,
residual charge and settling against the final code's own current; and its
plan, the controls ramping from code to code after a hold of twenty ramps,
the complements a skew later, and the final code's operating point, on a
fixture of its own with the DAC's roles."""

from __future__ import annotations

import math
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
from ledare.sim.simulator import Op, Tran
from ledare.spec.conditions import nominal
from ledare.spec.measurements.measurement_type import Fixture
from ledare.spec.measurements.roles_pb2 import Net, Source

_REFERENCE_A = 5e-6
# The nominal condition, which a plan is given and reads nothing of.
(_CONDITION,) = nominal.resolve(pdk_lib.load("gf180mcuD"))
_SUPPLY_V = 3.3
_CONTROLS = ("VA", "VAN", "VB", "VBN", "VC", "VCN")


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
            _parameters(skew=Quantity(value=skew, unit="s")), _fixture(), _CONDITION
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
            _CONDITION,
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
                    CodeTransition().plan(_parameters(**given), _fixture(), _CONDITION)


if __name__ == "__main__":
    unittest.main()
