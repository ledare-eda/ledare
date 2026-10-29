"""Session ownership, complete populations, and unchanged symmetry comparisons."""

from __future__ import annotations

import unittest
from unittest import mock

from ic.ledare import units
from ic.ledare.layout import (
    calibration,
    calibration_pb2,
    mirror,
    names,
    operating_point,
)
from ic.ledare.parameters_pb2 import NoParameters, NoRequirements
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.intents import moderate_match
from ic.ledare.schematic.schematic import Block, Netlist, ground, inp, out
from ic.ledare.spec import spec as spec_lib
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec, sigma


class BiasedSpec(
    Spec[NoParameters, NoRequirements],
    no_activity="a fixture of the calibration: biased at DC",
):
    @spec_lib.operating_point(typical=True)
    def biased(self, condition: Condition) -> Block:
        return self.dut  # The current simulation is replaced with known currents.


class UnbiasedSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of the calibration: its block is never biased",
    no_activity="a fixture of the calibration: nothing drives its block",
):
    pass


def _fixture(pdk: pdk_lib.Pdk) -> tuple[Block, str, dict[str, dict[str, float]]]:
    netlist = Netlist()
    part = pdk.device_class("core").nmos(w=units.um(2), l=units.um(1))
    lines = []
    currents = {}
    for index in range(4):
        name = f"M{index}"
        netlist.add(name, part, d=f"o{index}", g="g", s="vss", b="vss")
        lines.append(f"X{index} o{index} g vss.s{index} vss {part.cell}")
        lines.append(f"R{index} vss vss.s{index} {index + 1}")
        currents[name] = {"d": 5e-6, "s": -5e-6, "g": 0.0, "b": 0.0}
    netlist.add_intents(
        *moderate_match(
            (
                "M0",
                "M1",
            )
        )
    )
    netlist.add_intents(
        *moderate_match(
            (
                "M2",
                "M3",
            )
        )
    )
    dut = netlist.build(
        "bank", [inp("g"), ground("vss"), *(out(f"o{i}") for i in range(4))]
    )
    spice = "\n".join([".subckt bank g vss o0 o1 o2 o3", *lines, ".ends", ""])
    return dut, spice, currents


def _a_sample_a_session(pdk: pdk_lib.Pdk) -> pdk_lib.Pdk:
    """`pdk` with each Monte Carlo sample in a session of its own, as a
    descriptor that sets no `monte_carlo_session` has them."""
    descriptor = type(pdk.descriptor)()
    descriptor.CopyFrom(pdk.descriptor)
    descriptor.simulation.ClearField("monte_carlo_session")
    return pdk_lib.Pdk(descriptor)


class CalibrationTest(unittest.TestCase):
    def setUp(self) -> None:
        # Sessions of one sample, which the batches deal in turn;
        # test_sky130_sessions_stay_in_one_action takes sessions of eight.
        self.pdk = _a_sample_a_session(pdk_lib.load("gf180mcuD"))
        self.dut, self.spice, self.currents = _fixture(self.pdk)
        self.instance = BiasedSpec(self.dut, self.pdk, NoParameters())

    def _plan(self, samples: int = 19) -> calibration_pb2.CalibrationPlan:
        names.check(self.spice, self.dut.package)
        with mock.patch.object(
            operating_point, "device_currents", return_value=self.currents
        ):
            return calibration.plan(
                self.pdk, self.dut.package, self.spice, self.instance, samples
            )

    def _batches(
        self, planned: calibration_pb2.CalibrationPlan, count: int
    ) -> list[calibration_pb2.CalibrationBatch]:
        def difference(condition: Condition, bench: Block) -> float:
            return float(condition.sample**2) * 1e-5

        with mock.patch.object(
            operating_point, "unit_difference", side_effect=difference
        ):
            return [
                calibration.batch(planned, self.pdk, index, count)
                for index in range(count)
            ]

    def test_requests_are_deduplicated_and_comparisons_are_unchanged(self) -> None:
        planned = self._plan()
        self.assertEqual(len(planned.calibrations), 1)
        # The lower 95 % bound of the samples' spread, as the drops' limit
        # takes it.
        bound = sigma([sample**2 * 1e-5 for sample in range(1, 20)]).lower
        expected = mirror.compare_groups(
            self.spice,
            self.dut.package,
            operating=mirror.OperatingPoint(self.currents, lambda unit, amperes: bound),
            without=mirror.NO_SPEC,
        )
        for count in (1, 3, 16, 32):
            with self.subTest(count=count):
                batches = self._batches(planned, count)
                measured = calibration.collect(
                    planned,
                    list(reversed(batches)),
                    self.pdk,
                    self.dut.package,
                    self.spice,
                )
                self.assertEqual(
                    mirror.compare_groups(
                        self.spice,
                        self.dut.package,
                        operating=measured,
                        without=mirror.NO_SPEC,
                    ),
                    expected,
                )

    def test_only_this_batchs_samples_are_simulated(self) -> None:
        planned = self._plan()
        with mock.patch.object(
            operating_point, "unit_difference", return_value=1.0
        ) as measured:
            calibration.batch(planned, self.pdk, 0, 16)
            self.assertEqual(
                [call.args[0].sample for call in measured.call_args_list], [1, 17]
            )

    def test_sky130_sessions_stay_in_one_action(self) -> None:
        self.pdk = pdk_lib.load("sky130A")
        self.dut, self.spice, self.currents = _fixture(self.pdk)
        self.instance = BiasedSpec(self.dut, self.pdk, NoParameters())
        planned = self._plan()
        batches = self._batches(planned, 16)
        self.assertEqual([len(item.differences) for item in batches[:3]], [8, 8, 3])
        self.assertEqual(sum(bool(item.differences) for item in batches), 3)
        calibration.collect(planned, batches, self.pdk, self.dut.package, self.spice)

    def test_no_operating_point_and_off_groups_need_no_samples(self) -> None:
        for instance in (None, UnbiasedSpec(self.dut, self.pdk, NoParameters())):
            planned = calibration.plan(self.pdk, self.dut.package, self.spice, instance)
            self.assertFalse(planned.has_operating_point)
            self.assertIsNone(
                calibration.collect(
                    planned,
                    self._batches(planned, 3),
                    self.pdk,
                    self.dut.package,
                    self.spice,
                )
            )
        for terminals in self.currents.values():
            terminals["d"] = terminals["s"] = 0
        planned = self._plan()
        self.assertTrue(planned.has_operating_point)
        self.assertFalse(planned.calibrations)
        self.assertIsNotNone(
            calibration.collect(
                planned,
                self._batches(planned, 3),
                self.pdk,
                self.dut.package,
                self.spice,
            )
        )

    def test_incomplete_stale_and_misassigned_samples_fail(self) -> None:
        planned = self._plan()
        for kind in (
            "missing_batch",
            "duplicate_batch",
            "missing_sample",
            "duplicate_sample",
            "wrong_plan",
            "wrong_owner",
            "extra_sample",
        ):
            with self.subTest(kind=kind):
                batches = self._batches(planned, 3)
                if kind == "missing_batch":
                    batches.pop()
                elif kind == "duplicate_batch":
                    batches.append(batches[0])
                elif kind == "missing_sample":
                    del batches[0].differences[0]
                elif kind == "duplicate_sample":
                    batches[0].differences.add().CopyFrom(batches[0].differences[0])
                elif kind == "wrong_plan":
                    batches[0].plan_digest = b"stale"
                elif kind == "wrong_owner":
                    batches[0].differences.add().CopyFrom(batches[1].differences[0])
                else:
                    batches[0].differences[0].sample = 20
                with self.assertRaises(ValueError):
                    calibration.collect(
                        planned, batches, self.pdk, self.dut.package, self.spice
                    )
        with self.assertRaisesRegex(ValueError, "another circuit"):
            calibration.collect(
                planned,
                self._batches(planned, 3),
                self.pdk,
                self.dut.package,
                self.spice + "\n",
            )

    def test_simulator_errors_fail_the_action(self) -> None:
        with mock.patch.object(
            operating_point,
            "unit_difference",
            side_effect=RuntimeError("simulation failed"),
        ):
            with self.assertRaisesRegex(RuntimeError, "simulation failed"):
                calibration.batch(self._plan(), self.pdk, 0, 16)


if __name__ == "__main__":
    unittest.main()
