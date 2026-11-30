# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests simulation.py: a DC state's and an activity's currents simulated
at every MOSFET corner with every passive corner and each supply through
the pool's benches, in process, and read from them, and a DC state's and an
activity's terminals' voltages, which the voltage check reads; what a spec
declares, the conditions, and the pool's benches; and the limits filled
from estimates of Ledare's own, which cover a use or don't, as a block
takes them."""

from __future__ import annotations

import subprocess
import tempfile
import unittest
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any

import numpy as np
from python.runfiles import runfiles

from ledare.layout.tech import Tech, TechError
from ledare.pdk import check_estimates, pdk_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import value_in
from ledare.runfiles import own_path
from ledare.signoff import verification_pb2
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.check import measure_target
from ledare.signoff.electromigration.entering import Measured, Waveforms
from ledare.signoff.electromigration.limits import (
    derating,
    estimate_overrides,
    limits_of,
    uncovered,
)
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.electromigration.simulation import (
    _ActivityTerminals,
    _DcTerminals,
    _once,
    catalog,
    conditions_of,
    declared,
    prepared,
    simulated,
    simulated_voltages,
)
from ledare.signoff.electromigration.testing import (
    GF180,
    TECH,
    BiasedSpec,
    IdleSpec,
    LogicSpec,
    drawn_inverter,
    estimated_column,
    estimated_plate,
    inverter_spec,
    layer_of,
)
from ledare.signoff.pool_readings import of_spec
from ledare.signoff.readings import described
from ledare.signoff.symmetry import operating_point
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec, dc_states

# The period of the inverter's input in its activity, and the load that it
# drives there, as its bench states them (ledare/signoff/fixture_specs,
# inverter.bench and inverter_logic.spec).
PERIOD_S = 2e-9
LOAD_F = 20e-15


def _limit(
    tech: Tech, layer: str, celsius: float, figure: str = "unidirectional"
) -> float:
    """`layer`'s `figure` of a current limit at `celsius`, in mA per um of a
    wire's width or per cut: of its one entry, on no conductor below, in
    the column that covers `celsius` (`Tech.limit_column`), as the crate
    `tech` reads it (ledare/layout/model/tech_tests.rs); none of a layer
    that the limits mark unlimited, which the crate refuses."""
    assert layer not in tech.unlimited, f"{layer} is unlimited"
    (limit,) = [
        found
        for found in tech.limit_column(celsius).limits
        if found.layer == layer and not found.below
    ]
    return value_in(getattr(limit, figure), "mA" if tech.is_cut(layer) else "mA/um")


def _measured(
    spec: Spec[Any, Any],
    prepared: Mapping[At, Measured],
    asked: list[tuple[Spec[Any, Any], list[Condition]]],
) -> verification_pb2.ElectromigrationReport:
    """The check's report of the inverter's layout, of `spec`, at the
    currents `prepared`, simulated in this process, its program run as a
    sweep runs it (check.py's `measure_target`), as measure.py measured
    them before it went; each request of the pool's for them, its spec and
    its conditions, in `asked`, as the pool's own request drives a
    simulation."""

    def currents(
        given: Spec[Any, Any], conditions: Sequence[Condition]
    ) -> Mapping[At, Measured]:
        asked.append((given, list(conditions)))
        return prepared

    cell, package = drawn_inverter()
    readings = of_spec(
        spec, "//t:inverter", "gf180mcuD", "electromigration", currents=currents
    )
    return measure_target(cell, package, TECH, readings, "//t:inverter")


def _tested(report: verification_pb2.ElectromigrationReport) -> tuple[int, list[str]]:
    """The inverter's target's electromigration test of `report`, by the
    tests' program, run as the test runs it: its status, and the lines that
    it prints, the report's file first."""
    files = runfiles.Create()
    assert files is not None
    program = files.Rlocation(own_path("ledare/signoff/reading_tests/reading"))
    assert program is not None
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "report.binpb"
        path.write_bytes(report.SerializeToString())
        done = subprocess.run(
            [program, "electromigration", f"--report={path}", "--block=//t:inverter"],
            capture_output=True,
            text=True,
            check=False,
        )
    return done.returncode, done.stdout.splitlines()


class SimulationTest(unittest.TestCase):
    """The DC states' and the activities' currents, simulated."""

    def test_the_pools_benches_give_the_devices_currents(self) -> None:
        """At every MOSFET corner with every passive corner and each of the
        use's supplies, at its temperature, a bench each, whose two stages
        give what the operating point does in process; both supplies carry
        what flows through the inverter, the most at the fast corner and the
        highest supply, where the report names its wires' worst, with the
        typical passives, as the inverter has no resistor, so that every
        passive corner gives the same."""
        spec = inverter_spec()
        conditions = conditions_of(spec, TECH, "//t:inverter")
        self.assertEqual(len(conditions), 75)
        prepared = simulated(spec, conditions)
        self.assertEqual(
            list(prepared), [At("midway", c.describe()) for c in conditions]
        )
        state = next(s for s in dc_states(BiasedSpec) if s.name == "midway")
        for condition in (conditions[0], conditions[-1]):
            direct = operating_point.device_currents(
                state.testbench(spec, condition), spec.dut, condition
            )
            found = prepared[At("midway", condition.describe())]
            assert not isinstance(found, Waveforms)
            self.assertEqual(set(found), {"MP", "MN"})
            for device, terminals in direct.items():
                for terminal, amperes in terminals.items():
                    self.assertAlmostEqual(
                        found[device][terminal], amperes, delta=1e-12
                    )
        through = {
            at: currents["MN"]["d"]
            for at, currents in prepared.items()
            if not isinstance(currents, Waveforms)
        }
        most = max(through, key=lambda at: through[at])
        self.assertEqual(most.condition, "ff, 125 °C, vdd 3.63 V")
        nominal = At("midway", conditions[1].describe())
        self.assertEqual(nominal.condition, "tt, 125 °C, vdd 3.3 V")
        self.assertGreater(through[most], 1.1 * through[nominal])
        asked: list[tuple[Spec[Any, Any], list[Condition]]] = []
        report = _measured(spec, prepared, asked)
        # The pool asks once, of the spec, at every condition in its order.
        self.assertEqual([(id(s), c) for s, c in asked], [(id(spec), conditions)])
        self.assertEqual(report.error, "")
        amperes = {net.net: net.amperes for net in report.nets}
        self.assertAlmostEqual(amperes["vdd"] / through[most], 1, places=3)
        self.assertAlmostEqual(amperes["vss"] / through[most], 1, places=3)
        worst = layer_of(report, "vdd", "m1").worst
        self.assertEqual(worst.condition, most.condition)
        self.assertEqual(catalog(inverter_spec(cls=IdleSpec), []).entries, [])
        self.assertEqual(
            conditions_of(inverter_spec(cls=IdleSpec), TECH, "//t:inverter"), []
        )

    def test_the_pools_benches_keep_the_terminals_voltages(self) -> None:
        """The DC state's bench keeps each terminal's voltage, which the held
        devices' stage held it at, beside its current: at each condition, the
        inverter's input at half the supply, both sources on the rails, and
        both drains on its output."""
        spec = inverter_spec()
        conditions = conditions_of(spec, TECH, "//t:inverter")
        found = simulated_voltages(spec, conditions)
        self.assertEqual(
            list(found.states), [At("midway", c.describe()) for c in conditions]
        )
        self.assertEqual(found.periods, {})
        for condition in conditions:
            with self.subTest(condition=condition.describe()):
                volts = found.states[At("midway", condition.describe())]
                self.assertEqual(set(volts), {"MP", "MN"})
                mp, mn = volts["MP"], volts["MN"]
                self.assertEqual(set(mp), {"d", "g", "s", "b"})
                for terminal, expected in (
                    (mp["s"], condition.vdd),
                    (mp["b"], condition.vdd),
                    (mp["g"], condition.vdd / 2),
                    (mn["g"], condition.vdd / 2),
                    (mn["s"], 0),
                    (mn["b"], 0),
                    (mp["d"], mn["d"]),
                ):
                    self.assertAlmostEqual(terminal, expected, delta=1e-9)
                self.assertGreater(mn["d"], 0)
                self.assertLess(mn["d"], condition.vdd)

    def test_an_activitys_bench_keeps_the_terminals_voltages(self) -> None:
        """The activity's bench keeps each terminal's voltage at each time
        of the period, at the times of its currents: the inverter's sources
        and bodies on the rails, its gates following the input's source from
        rail to rail, and its drains on its output, which an ideal edge
        kicks beyond the rails through the gates' overlap."""
        spec = inverter_spec(cls=LogicSpec)
        conditions = conditions_of(spec, TECH, "//t:inverter")[:2]
        currents = simulated(spec, conditions)
        found = simulated_voltages(spec, conditions)
        self.assertEqual(
            list(found.periods), [At("cycling", c.describe()) for c in conditions]
        )
        self.assertEqual(found.states, {})
        for condition in conditions:
            with self.subTest(condition=condition.describe()):
                at = At("cycling", condition.describe())
                period = found.periods[at]
                waveforms = currents[at]
                assert isinstance(waveforms, Waveforms)
                np.testing.assert_array_equal(period.times, waveforms.times)
                mp, mn = period.volts["MP"], period.volts["MN"]
                self.assertEqual(set(mp), {"d", "g", "s", "b"})
                for rail, expected in (
                    (mp["s"], condition.vdd),
                    (mp["b"], condition.vdd),
                    (mn["s"], 0),
                    (mn["b"], 0),
                ):
                    np.testing.assert_allclose(rail, expected, atol=1e-6)
                np.testing.assert_allclose(mp["g"], mn["g"], atol=1e-9)
                np.testing.assert_allclose(mp["d"], mn["d"], atol=1e-9)
                self.assertAlmostEqual(float(np.min(mn["g"])), 0, delta=1e-6)
                self.assertAlmostEqual(
                    float(np.max(mn["g"])), condition.vdd, delta=1e-6
                )
                self.assertGreater(float(np.max(mn["d"])), condition.vdd)
                self.assertLess(float(np.min(mn["d"])), 0)

    def test_an_activitys_benches_give_the_devices_currents(self) -> None:
        """The inverter's input cycling, at every MOSFET corner with every
        passive corner and each of the use's supplies, which its circuit,
        without the PDK's resistors and capacitors, simulates once for every
        passive corner: the devices placed in the testbench, each
        terminal through a 0 V source, give each terminal's current over
        the transient's last period, whose terminals' currents add up to
        nothing, device by device; vdd carries at least the load's charge
        each period, the most at the highest supply. The layout carries
        them with nothing left over, the output's current reversing."""
        spec = inverter_spec(cls=LogicSpec)
        conditions = conditions_of(spec, TECH, "//t:inverter")
        self.assertEqual(len(conditions), 75)
        prepared = simulated(spec, conditions)
        self.assertEqual(
            list(prepared), [At("cycling", c.describe()) for c in conditions]
        )
        supplied: dict[str, float] = {}
        for condition in conditions:
            found = prepared[At("cycling", condition.describe())]
            assert isinstance(found, Waveforms)
            self.assertAlmostEqual(found.times[0], PERIOD_S, delta=1e-18)
            self.assertAlmostEqual(found.times[-1], 2 * PERIOD_S, delta=1e-18)
            self.assertEqual(set(found.currents), {"MP", "MN"})
            for device, terminals in found.currents.items():
                total = sum(terminals.values())
                size = sum(np.abs(w) for w in terminals.values())
                self.assertLess(
                    float(np.max(np.abs(total) - 1e-6 * size)), 1e-12, device
                )
            charge = float(np.trapz(found.currents["MP"]["s"], found.times))
            self.assertGreater(charge, LOAD_F * condition.vdd)
            supplied[condition.describe()] = charge / PERIOD_S
        self.assertEqual(
            max(supplied, key=lambda at: supplied[at])[-8:], "vdd 3.63 V"[-8:]
        )
        asked: list[tuple[Spec[Any, Any], list[Condition]]] = []
        report = _measured(spec, prepared, asked)
        # The pool asks once, of the spec, at every condition in its order.
        self.assertEqual([(id(s), c) for s, c in asked], [(id(spec), conditions)])
        self.assertEqual(report.error, "")
        self.assertEqual(list(report.activities), ["cycling"])
        self.assertLessEqual(
            {m.worst.figure for n in report.nets for m in n.layers},
            {"average", "bidirectional"},
        )
        # The target's test passes it, as the tests' program judges it.
        status, said = _tested(report)
        self.assertEqual(status, 0, said)
        self.assertTrue(said[0].startswith("Report: "), said)
        cell, _ = drawn_inverter()
        self.assertEqual(
            said[1],
            f"Electromigration of {cell.name} on gf180mcuD, at a junction of "
            "125 °C, held to the limits of 125 °C; the activity cycling at tt, "
            "ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 125 °C, vdd 2.97, "
            "3.3 and 3.63 V",
        )

    def test_one_entry_a_state_and_condition(self) -> None:
        """Two benches at one condition would keep one state's currents
        there in one entry, so reading them fails, naming it."""
        spec = inverter_spec()
        condition = conditions_of(spec, TECH, "//t:inverter")[0]
        with self.assertRaisesRegex(
            ElectromigrationError,
            "the DC states or the activities are simulated twice at one "
            "condition: midway at tt, "
            "125 °C, vdd 2.97 V",
        ):
            prepared(
                spec, [_DcTerminals(spec, condition), _DcTerminals(spec, condition)]
            )


class ConditionsTest(unittest.TestCase):
    """What the check simulates, and at which conditions, without
    simulating."""

    def test_what_a_spec_declares(self) -> None:
        self.assertEqual(declared(BiasedSpec), ["the DC state midway"])
        self.assertEqual(declared(LogicSpec), ["the activity cycling"])
        self.assertEqual(declared(IdleSpec), [])
        self.assertEqual(declared(None), [])

    def test_the_conditions_in_words(self) -> None:
        """Each of their corners, passive corners, temperatures and supplies
        once, in their order."""
        conditions = conditions_of(
            inverter_spec(celsius=85, scales=(0.8, 1.2)), TECH, "//t:inverter"
        )
        self.assertEqual(
            described(conditions),
            "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 85 °C, "
            "vdd 2.64 and 3.96 V",
        )
        self.assertEqual(
            described(conditions[:1]), "tt, passives tt, 85 °C, vdd 2.64 V"
        )

    def test_a_pdk_without_limits(self) -> None:
        bare = pdk_pb2.Pdk()
        bare.CopyFrom(GF180.descriptor)
        bare.signoff.electromigration.limits.ClearField("columns")
        with self.assertRaisesRegex(
            ElectromigrationError,
            "//t:inverter on gf180mcuD: gf180mcuD's descriptor gives no "
            "electromigration limits",
        ):
            conditions_of(inverter_spec(), Tech(pdk_lib.Pdk(bare)), "//t:inverter")

    def test_the_pools_benches(self) -> None:
        """A bench of each kind at each condition, measuring each state or
        activity of its kind; none without a spec or conditions."""
        for cls, kind, name in (
            (BiasedSpec, _DcTerminals, "midway"),
            (LogicSpec, _ActivityTerminals, "cycling"),
        ):
            with self.subTest(spec=cls.__name__):
                spec = inverter_spec(cls=cls)
                conditions = conditions_of(spec, TECH, "//t:inverter")[:2]
                found = catalog(spec, conditions)
                benches = [entry.bench for entry in found.entries]
                self.assertEqual([type(b) for b in benches], [kind, kind])
                self.assertEqual(
                    [
                        b.condition
                        for b in benches
                        if isinstance(b, (_DcTerminals, _ActivityTerminals))
                    ],
                    conditions,
                )
                self.assertEqual(
                    [entry.call.args for entry in found.entries], [(name,), (name,)]
                )
        spec = inverter_spec()
        conditions = conditions_of(spec, TECH, "//t:inverter")
        self.assertEqual(catalog(None, conditions).entries, [])
        self.assertEqual(catalog(spec, []).entries, [])


class _Counted(At):
    """A state at a condition that counts how often it is compared."""

    compared = 0

    def __eq__(self, other: object) -> bool:
        _Counted.compared += 1
        return tuple.__eq__(self, other)

    __hash__ = At.__hash__


class OnceTest(unittest.TestCase):
    def test_twice_is_counted_once(self) -> None:
        """Every pair of a state and a condition twice, as accepted supplies
        that `describe` gives alike make it: the error names each, sorted,
        and the pairs are compared about once each, not once for each other
        pair, which 400 of them would make 160,000 times."""
        ats = [
            (_Counted(f"s{k:03d}", "tt, 125 °C, vdd 3.3 V"), k) for k in range(200)
        ] * 2
        _Counted.compared = 0
        with self.assertRaises(ElectromigrationError) as raised:
            _once(ats)
        self.assertLess(_Counted.compared, 10 * len(ats))
        self.assertTrue(
            str(raised.exception).startswith(
                "the DC states or the activities are simulated twice at one "
                "condition: s000 at tt, 125 °C, vdd 3.3 V, s001 at tt, "
            )
        )
        self.assertTrue(str(raised.exception).endswith("s199 at tt, 125 °C, vdd 3.3 V"))


class LimitsTest(unittest.TestCase):
    """The PDK's limits filled from estimates of Ledare's own, as the pool's
    planning and its checks fill them (`limits_of`): a column above the
    PDK's hottest covers a use there, unless the block declines it, and is
    the block's own derating where it gives one."""

    def setUp(self) -> None:
        self.column = estimated_column()
        self.plate = estimated_plate()

    def test_a_column_covers_a_use_above_the_hottest(self) -> None:
        with self.assertRaisesRegex(TechError, "no source covers gf180mcuD at 150 °C"):
            conditions_of(inverter_spec(celsius=150), TECH, "//t:inverter")
        found = limits_of(GF180, [self.column], [self.plate])
        tech = Tech(found.pdk)
        conditions = conditions_of(inverter_spec(celsius=150), tech, "//t:inverter")
        self.assertEqual({c.temperature_c for c in conditions}, {150})
        self.assertEqual(value_in(tech.limit_column(150).temperature, "degC"), 150)
        self.assertAlmostEqual(_limit(tech, "m1", 150), 0.5 * 0.67)
        self.assertAlmostEqual(_limit(tech, "capm", 150), 0.4)
        self.assertAlmostEqual(_limit(tech, "capm", 90), 0.8)
        self.assertNotIn("capm", tech.unlimited)
        self.assertEqual(found.deratings, {"estimated_column": 0.5})
        self.assertEqual(derating(GF180, self.column), 0.5)
        self.assertEqual(
            sorted(f.figure for f in found.filled.of(check_estimates.ELECTROMIGRATION)),
            ["110 °C: capm", "125 °C: capm", "150 °C", "150 °C: capm", "85 °C: capm"],
        )
        # The PDK's own, untouched.
        self.assertEqual(found.pdk.descriptor.layout, GF180.descriptor.layout)
        self.assertIn("capm", Tech(GF180).unlimited)

    def test_a_declined_column_covers_nothing(self) -> None:
        """A use above the hottest fails as where no source covers it; the
        check's figures alone still fill the PDK's columns."""
        found = limits_of(
            GF180, [self.column], [self.plate], declined=["estimated_column"]
        )
        tech = Tech(found.pdk)
        with self.assertRaisesRegex(
            TechError, "no source covers gf180mcuD at 150 °C"
        ) as raised:
            conditions_of(inverter_spec(celsius=150), tech, "//t:inverter")
        self.assertAlmostEqual(_limit(tech, "capm", 125), 0.6)
        self.assertEqual(found.deratings, {})
        self.assertEqual(found.declined, {"estimated_column": (150.0,)})
        # The error names the decline that left the use uncovered, as the
        # check's report says it; not one above the declined column, nor
        # where no limits are given.
        error = str(raised.exception)
        self.assertEqual(
            uncovered(error, found),
            f"{error}; the target declines estimated_column, Ledare's estimate "
            "of the limits above the PDK's hottest, which would cover it",
        )
        with self.assertRaises(TechError) as hotter:
            conditions_of(inverter_spec(celsius=175), tech, "//t:inverter")
        self.assertEqual(uncovered(str(hotter.exception), found), str(hotter.exception))
        self.assertEqual(uncovered(error, None), error)
        self.assertEqual(
            uncovered(error, limits_of(GF180, [self.column], [self.plate])), error
        )

    def test_an_overridden_column_is_the_blocks_derating(self) -> None:
        """Every figure of the column, the block's share of the hottest's;
        Ledare's derating stays what the report names."""
        found = limits_of(
            GF180, [self.column], overrides=estimate_overrides(["estimated_column|0.4"])
        )
        tech = Tech(found.pdk)
        self.assertAlmostEqual(_limit(tech, "m1", 150), 0.4 * 0.67)
        self.assertAlmostEqual(_limit(tech, "via1", 150, "bidirectional"), 0.4 * 0.28)
        self.assertEqual(found.deratings, {"estimated_column": 0.5})

    def test_a_derating_holds_nothing_above_the_hottests_figures(self) -> None:
        """A block's derating above 1 would hold the column above the
        PDK's hottest more loosely than the hottest: the merge refuses
        it."""
        with self.assertRaisesRegex(check_estimates.FillError, "looser than its"):
            limits_of(GF180, [self.column], overrides={"estimated_column": 1.5})
        found = limits_of(GF180, [self.column], overrides={"estimated_column": 1.0})
        self.assertAlmostEqual(_limit(Tech(found.pdk), "m1", 150), 0.67)

    def test_what_a_block_takes_is_of_what_the_planning_reads(self) -> None:
        for declined, overrides in (
            (["estimated_plate"], {}),
            ([], {"estimated_other": 0.4}),
            (["estimated_column"], {"estimated_column": 0.4}),
            ([], {"estimated_column": 0.0}),
        ):
            with self.subTest(declined=declined, overrides=overrides):
                with self.assertRaises(ValueError):
                    limits_of(GF180, [self.column], [self.plate], declined, overrides)
        with self.assertRaisesRegex(ValueError, "isn't <estimate>"):
            estimate_overrides(["estimated_column"])


if __name__ == "__main__":
    unittest.main()
