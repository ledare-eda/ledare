# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Session ownership, complete populations, and unchanged symmetry comparisons."""

from __future__ import annotations

import unittest
from typing import cast
from unittest import mock

from ledare import units
from ledare.circuit import circuit_pb2, external_spice
from ledare.layout import names
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity
from ledare.schematic.intents import (
    EqualCouplingPerUnit,
    moderate_match,
    precise_match,
)
from ledare.schematic.schematic import Block, Netlist, ground, inp, out
from ledare.signoff.symmetry import (
    calibration,
    calibration_pb2,
    group_comparisons,
    mirror,
    operating_point,
)
from ledare.spec import spec as spec_lib
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec, sigma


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


class _Undeclared:
    """A spec of a class that makes no class statement, which declares
    nothing of its block's DC states."""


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
        # test_sky130_sessions_stay_in_one_action takes calibration chunks.
        self.pdk = _a_sample_a_session(pdk_lib.load("gf180mcuD"))
        self.dut, self.spice, self.currents = _fixture(self.pdk)
        self.instance = BiasedSpec(self.dut, self.pdk, NoParameters())

    def _plan(self, samples: int = 19) -> calibration_pb2.CalibrationPlan:
        # The fixture's netlist names its nets as the schematic does, as
        # the names check (the crate `net_names`) holds an extraction's:
        # each of its devices is a schematic device, and each schematic
        # device is among them.
        parsed = external_spice.parse(
            "bank", self.spice, external_spice.vocabulary(self.pdk.descriptor)
        )
        found = names.matched(parsed, self.dut.package)
        nets = names.flat_nets(self.dut.package)
        self.assertEqual(
            [device.name for device, _ in found],
            [device.name for device in names.extracted_devices(parsed, nets)],
        )
        self.assertEqual(
            {device.name for _, group in found for device in group},
            {device.name for device in names.schematic_devices(self.dut.package)},
        )
        with mock.patch.object(
            operating_point, "device_state", return_value=(self.currents, {})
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
        bound = sigma(
            [Quantity(value=sample**2 * 1e-5, unit="V") for sample in range(1, 20)]
        ).lower
        # The crate's comparison, as the check's program compares it
        # (group_comparisons.py).
        expected = group_comparisons.groups(
            self.pdk,
            self.spice,
            self.dut.package,
            mirror.OperatingPoint(self.currents, lambda unit, amperes: bound),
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
                    group_comparisons.groups(
                        self.pdk,
                        self.spice,
                        self.dut.package,
                        measured.operating,
                        units=measured.units,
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
        planned = self._plan(samples=67)
        batches = self._batches(planned, 16)
        self.assertEqual([len(item.differences) for item in batches[:3]], [32, 32, 3])
        self.assertEqual(sum(bool(item.differences) for item in batches), 3)
        calibration.collect(planned, batches, self.pdk, self.dut.package, self.spice)

    def test_declared_and_serial_calibration_requests_match(self) -> None:
        """The pool and serial batches own the same complete seed chunks,
        including both kinds of unit and an incomplete final population."""
        for name in ("sky130A", "gf180mcuD"):
            self.pdk = pdk_lib.load(name)
            self.dut, self.spice, self.currents = _fixture(self.pdk)
            self.instance = BiasedSpec(self.dut, self.pdk, NoParameters())
            planned = self._plan(samples=35)
            part = self.pdk.resistor_class("poly_high").resistor(l=units.um(6))
            passive = part.device("R", {pin: pin for pin in part.pins})
            planned.calibrations.add(passive=passive)
            bench = calibration._CalibrationBench(
                self.pdk, self.instance, self.dut.package, self.spice, None
            )
            with mock.patch.object(calibration, "plan", return_value=planned):
                prepared = bench._plan()
            assert isinstance(prepared, calibration.Step)
            expected = [
                simulation.lowered().request.SerializeToString(deterministic=True)
                for simulation in prepared.simulations
            ]
            found: dict[tuple[int, int], bytes] = {}

            def unit_difference(at: Condition, unit: Block) -> float:
                found[0, at.sample] = at._simulator.lowered(
                    unit, (operating_point.Op(),), ()
                ).request.SerializeToString(deterministic=True)
                return float(at.sample)

            def passive_difference(
                at: Condition, unit: circuit_pb2.Device
            ) -> tuple[float, float]:
                found[1, at.sample] = at._simulator.lowered(
                    operating_point.passive_bench(unit),
                    operating_point.passive_analyses(unit),
                    (),
                ).request.SerializeToString(deterministic=True)
                return float(at.sample), 1.0

            with (
                mock.patch.object(
                    operating_point, "unit_difference", side_effect=unit_difference
                ),
                mock.patch.object(
                    operating_point,
                    "passive_difference",
                    side_effect=passive_difference,
                ),
            ):
                batches = [
                    calibration.batch(planned, self.pdk, index, 5) for index in range(5)
                ]
            self.assertEqual(
                [found[group, sample] for group in range(2) for sample in range(1, 36)],
                expected,
            )
            # Four whole sessions are assigned; the fifth action is empty.
            self.assertEqual(
                [len(batch.differences) for batch in batches], [32, 3, 32, 3, 0]
            )
            calibration.collect(
                planned, batches, self.pdk, self.dut.package, self.spice
            )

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
                ).operating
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
            ).operating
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

    def test_capacitors_units_without_an_operating_point(self) -> None:
        """A group of capacitors asks for its units' spread for its coupling
        without a DC state: once for its one unit, whose samples deal the
        estimates, reduced as a MOSFET's are."""
        netlist = Netlist()
        mim = self.pdk.capacitor_class("mim")
        lines = []
        for name, count in (("C1", 1), ("C2", 2)):
            part = mim.capacitor(w=units.um(5), l=units.um(5), multiplier=count)
            netlist.add(name, part, a="top", b=f"b{count}")
            lines += [f"X{name}{k} top b{count} {part.cell}" for k in range(count)]
        netlist.add_intents(*precise_match(("C1", "C2")))
        dut = netlist.build("array", [out("top"), inp("b1"), inp("b2")])
        spice = "\n".join([".subckt array top b1 b2", *lines, ".ends", ""])
        instance = UnbiasedSpec(dut, self.pdk, NoParameters())
        planned = calibration.plan(self.pdk, dut.package, spice, instance, 19)
        self.assertFalse(planned.has_operating_point)
        (requested,) = planned.calibrations
        self.assertEqual(requested.passive.pdk_capacitor.multiplier, 1)
        self.assertEqual(
            requested.resting,
            "with the `mim` mismatch that Ledare reads from the PDK's documented "
            "matching",
        )

        def difference(
            condition: Condition, unit: circuit_pb2.Device
        ) -> tuple[float, float]:
            return float(condition.sample) * 1e-3, 50e-15

        with mock.patch.object(
            operating_point, "passive_difference", side_effect=difference
        ) as measured:
            batches = [calibration.batch(planned, self.pdk, k, 3) for k in range(3)]
        self.assertEqual(measured.call_count, 19)
        calibrated = calibration.collect(planned, batches, self.pdk, dut.package, spice)
        self.assertIsNone(calibrated.operating)
        found = calibrated.units(requested.passive)
        self.assertAlmostEqual(
            found.spread,
            sigma([Quantity(value=k * 1e-3, unit="1") for k in range(1, 20)]).lower,
        )
        self.assertAlmostEqual(found.value, 50e-15)
        (group,) = group_comparisons.groups(
            self.pdk, spice, dut.package, units=calibrated.units
        )
        self.assertEqual(group.rules[1].shortfalls, [])

    def test_capacitors_in_series_plan_no_units(self) -> None:
        """Three capacitors in series share no net that every member is on,
        so their coupling compares nothing: without a DC state, the plan
        asks for no units and the pool has nothing to simulate."""
        netlist = Netlist()
        part = self.pdk.capacitor_class("mim").capacitor(w=units.um(5), l=units.um(5))
        chain = (("C1", "a", "n1"), ("C2", "n1", "n2"), ("C3", "n2", "b"))
        for name, a, b in chain:
            netlist.add(name, part, a=a, b=b)
        netlist.add_intents(*precise_match(("C1", "C2", "C3")))
        dut = netlist.build("chain", [inp("a"), out("b")])
        lines = [f"X{name} {a} {b} {part.cell}" for name, a, b in chain]
        spice = "\n".join([".subckt chain a b", *lines, ".ends", ""])
        instance = UnbiasedSpec(dut, self.pdk, NoParameters())
        planned = calibration.plan(self.pdk, dut.package, spice, instance, 19)
        self.assertEqual(list(planned.calibrations), [])
        self.assertEqual(
            calibration.catalog(self.pdk, dut.package, spice, instance).entries, []
        )

    def test_the_specs_declarations_are_read_of_its_class(self) -> None:
        """A group of capacitors whose coupling alone is matched, which asks
        for no DC state, of a spec object of a class that makes no class
        statement: the planner reads what the spec's class declares of its
        DC states, which refuses it, as it did when it compared the groups
        in Python (`operating_point.unchecked_drops`), rather than planning
        a capacitor's units as for a block without a spec (!1377's
        review)."""
        netlist = Netlist()
        mim = self.pdk.capacitor_class("mim")
        lines = []
        for name, count in (("C1", 1), ("C2", 2)):
            part = mim.capacitor(w=units.um(5), l=units.um(5), multiplier=count)
            netlist.add(name, part, a="top", b=f"b{count}")
            lines += [f"X{name}{k} top b{count} {part.cell}" for k in range(count)]
        netlist.add_intents(
            *precise_match(("C1", "C2"), electrical=(EqualCouplingPerUnit(),))
        )
        dut = netlist.build("array", [out("top"), inp("b1"), inp("b2")])
        spice = "\n".join([".subckt array top b1 b2", *lines, ".ends", ""])
        undeclared = cast(Spec, _Undeclared())
        with self.assertRaisesRegex(
            TypeError,
            "^_Undeclared answers for no block's DC states or activities: only "
            "a subclass of Spec does",
        ):
            calibration.plan(self.pdk, dut.package, spice, undeclared, 19)
        # Of a block without a spec, its units.
        (requested,) = calibration.plan(
            self.pdk, dut.package, spice, None, 19
        ).calibrations
        self.assertTrue(requested.HasField("passive"))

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
