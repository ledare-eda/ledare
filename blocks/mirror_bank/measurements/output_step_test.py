"""OutputStep (output_step.py): its reductions of a step's waveforms, its
plan, the stepped ammeter driven from the held level less each voltage, and
its refusals, on a fixture of its own, without simulating."""

from __future__ import annotations

import math
import unittest

import numpy as np

from blocks.mirror_bank.measurements import output_step_pb2
from blocks.mirror_bank.measurements.output_step import (
    OutputStep,
    ramp_end,
    step_response,
)
from blocks.mirror_bank.measurements.output_step_pb2 import OutputStepParameters
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.sim.simulator import Tran
from ledare.spec.conditions import nominal
from ledare.spec.measurements.measurement_type import Fixture, RoleError, drive
from ledare.spec.measurements.roles_pb2 import Net, Source

_PDK = pdk_lib.load("gf180mcuD")
_HELD = 1.65


def _times(count: int) -> np.ndarray:
    return np.arange(-1, count - 1, dtype=float) * 1e-9


def _response(
    current: list[float],
    sample_s: tuple[float, ...] = (),
    fractions: tuple[float, ...] = (),
) -> output_step_pb2.OutputStep:
    return step_response(
        "outd",
        _times(len(current)),
        np.array([0.4] + [1.4] * (len(current) - 1)),
        np.array([0.7, 0.69] + [0.7] * (len(current) - 2)),
        {"outa": np.array(current) * 1e-6},
        sample_s,
        fractions,
    )


def _held() -> Block:
    """Two outputs held at `_HELD` by VOUT through their ammeters, AA and
    AD, each loaded by a resistor, and ibias fed by IBIAS into a
    resistor."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("IBIAS", parts.isource(5e-6), p="gnd", n="ibias")
    netlist.add("RBIAS", parts.resistor(1e5), a="ibias", b="gnd")
    netlist.add("VOUT", parts.vsource(_HELD), p="vo", n="gnd")
    for name, net in (("AA", "outa"), ("AD", "outd")):
        netlist.add(name, parts.vsource(0.0), p="vo", n=net)
        netlist.add(f"R{net.upper()}", parts.resistor(1e5), a=net, b="gnd")
    return netlist.build("held", [ground("gnd")])


def _parameters(**changed: object) -> OutputStepParameters:
    parameters = OutputStepParameters(
        ammeters=[Source(name="AA"), Source(name="AD")],
        stepped=Source(name="AD"),
        held=Source(name="VOUT"),
        input=Net(name="ibias"),
        before=Quantity(value=_HELD - 0.5, unit="V"),
        after=Quantity(value=_HELD + 0.5, unit="V"),
        rise=Quantity(value=1e-9, unit="s"),
        observe=Quantity(value=4e-7, unit="s"),
        samples=[Quantity(value=2e-8, unit="s")],
        fractions=[Quantity(value=0.01, unit="1")],
    )
    for name, value in changed.items():
        field = getattr(parameters, name)
        if isinstance(value, Quantity):
            field.CopyFrom(value)
        else:
            field.name = str(value)
    return parameters


class StepResponseTest(unittest.TestCase):
    def test_signed_error_is_interpolated_from_the_initial_current(self) -> None:
        last = float(np.nextafter(_times(5)[-1], math.inf))
        response = _response([10, 12, 10, 8, 10], sample_s=(5e-10, 1.5e-09, last))
        errors = [value_in(e, "1") for e in response.outputs["outa"].error]
        self.assertAlmostEqual(errors[0], 0.1)
        self.assertAlmostEqual(errors[1], -0.1)
        self.assertAlmostEqual(errors[2], 0.0)
        absolute = [value_in(e, "1") for e in response.outputs["outa"].absolute_error]
        self.assertAlmostEqual(absolute[1], 0.1)
        self.assertAlmostEqual(value_in(response.bias_kick, "V"), 0.01)

    def test_recovery_waits_for_the_last_excursion(self) -> None:
        response = _response([10, 12, 10, 12, 10, 10], fractions=(0.05,))
        (settling,) = response.outputs["outa"].settling
        self.assertAlmostEqual(value_in(settling, "s"), 3e-9)

    def test_a_persistent_change_does_not_settle_to_its_new_current(self) -> None:
        response = _response([10, 12, 11, 11], sample_s=(2e-09,), fractions=(0.05,))
        (settling,) = response.outputs["outa"].settling
        self.assertEqual(value_in(settling, "s"), math.inf)
        (error,) = response.outputs["outa"].error
        self.assertAlmostEqual(value_in(error, "1"), 0.1)

    def test_always_inside_the_band_is_zero_and_zero_current_is_undefined(self) -> None:
        (settling,) = (
            _response([10, 10, 10], fractions=(0.01,)).outputs["outa"].settling
        )
        self.assertEqual(value_in(settling, "s"), 0.0)
        for asked in ({"sample_s": (0.0,)}, {"fractions": (0.01,)}):
            with self.subTest(asked=asked):
                outa = _response([0, 1, 0], **asked).outputs["outa"]
                self.assertEqual(len(outa.error), 0)
                self.assertEqual(len(outa.absolute_error), 0)
                self.assertEqual(len(outa.settling), 0)
                # Its waveform is kept.
                self.assertEqual(len(outa.current), 3)

    def test_a_zero_current_output_leaves_the_others_figures(self) -> None:
        response = step_response(
            "outd",
            _times(3),
            np.array([0.4, 1.4, 1.4]),
            np.array([0.7, 0.69, 0.7]),
            {
                "outa": np.array([10, 11, 10]) * 1e-6,
                "outd": np.array([0, 20, 40]) * 1e-6,
            },
            (0.0,),
            (0.05,),
        )
        (error,) = response.outputs["outa"].error
        self.assertAlmostEqual(value_in(error, "1"), 0.1)
        self.assertEqual(len(response.outputs["outa"].settling), 1)
        outd = response.outputs["outd"]
        self.assertEqual((len(outd.error), len(outd.settling)), (0, 0))

    def test_invalid_times_and_bands_are_refused(self) -> None:
        for after in (-1e-9, 2e-9, math.nan, math.inf):
            with self.subTest(after=after):
                with self.assertRaisesRegex(ValueError, "observation window"):
                    _response([10, 11, 10], sample_s=(after,))
        for fraction in (0.0, -0.01, math.nan, math.inf):
            with self.subTest(fraction=fraction):
                with self.assertRaisesRegex(ValueError, "finite and positive"):
                    _response([10, 11, 10], fractions=(fraction,))


class OutputStepTest(unittest.TestCase):
    def test_its_plan_drives_the_stepped_ammeter_about_the_held_level(self) -> None:
        """A hold of twenty ramps at the voltage before, the ramp to the
        voltage after, each the held level less its ammeter's drive, and
        a step of at most a tenth of the ramp or a thousandth of the
        window."""
        (condition,) = nominal.resolve(_PDK)
        planned = OutputStep().plan(_parameters(), Fixture(_held()), condition)
        end = ramp_end(1e-9)
        self.assertEqual(end, 21e-9)
        maximum = min(1e-9 / 10, 4e-7 / 1000)
        self.assertEqual(
            planned.analyses, (Tran(min(1e-9 / 50, maximum), end + 4e-7, maximum),)
        )
        before = _HELD - (_HELD - 0.5)
        after = _HELD - (_HELD + 0.5)
        self.assertEqual(
            planned.drives,
            (
                drive(
                    "AD",
                    before,
                    transient=[(0.0, before), (20e-9, before), (end, after)],
                ),
            ),
        )
        # A longest step of its own, where it is less.
        fine = OutputStep().plan(
            _parameters(max_step=Quantity(value=50e-12, unit="s")),
            Fixture(_held()),
            condition,
        )
        self.assertEqual(
            fine.analyses,
            (Tran(min(1e-9 / 50, 50e-12), end + 4e-7, 50e-12),),
        )

    def test_its_roles_and_times_are_refused_where_they_mean_nothing(self) -> None:
        (condition,) = nominal.resolve(_PDK)
        for changed, error, why in (
            ({"stepped": "VOUT"}, RoleError, "VOUT is none of the outputs' ammeters"),
            ({"held": "VX"}, RoleError, "no element 'VX'"),
            (
                {"before": Quantity(value=math.nan, unit="V")},
                ValueError,
                "output voltages must be finite",
            ),
            (
                {"rise": Quantity(value=0.0, unit="s")},
                ValueError,
                "finite and positive",
            ),
            (
                {"max_step": Quantity(value=-1e-12, unit="s")},
                ValueError,
                "max_step_s must be finite and positive",
            ),
        ):
            with self.subTest(why=why):
                with self.assertRaisesRegex(error, why):
                    OutputStep().plan(
                        _parameters(**changed), Fixture(_held()), condition
                    )


if __name__ == "__main__":
    unittest.main()
