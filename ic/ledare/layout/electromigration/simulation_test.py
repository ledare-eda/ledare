"""Tests simulation.py: a DC state's and an activity's currents simulated
at every MOSFET corner with every passive corner and each supply through
the pool's benches, in process, and read from them, and a DC state's and an
activity's terminals' voltages, which the voltage check reads; and what a
spec declares, the conditions, and the pool's benches."""

from __future__ import annotations

import unittest

import numpy as np

from ic.ledare.layout import operating_point
from ic.ledare.layout.electromigration.entering import At, Waveforms
from ic.ledare.layout.electromigration.measure import measure
from ic.ledare.layout.electromigration.report import summary
from ic.ledare.layout.electromigration.shapes import ElectromigrationError
from ic.ledare.layout.electromigration.simulation import (
    _ActivityTerminals,
    _DcTerminals,
    catalog,
    conditions_of,
    declared,
    described,
    prepared,
    simulated,
    simulated_voltages,
)
from ic.ledare.layout.electromigration.testing import (
    GF180,
    LOAD_F,
    PERIOD_S,
    TECH,
    BiasedSpec,
    IdleSpec,
    LogicSpec,
    check_inverter,
    drawn_inverter,
    inverter_spec,
    layer_of,
)
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2
from ic.ledare.spec.spec import dc_states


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
        cell, package = drawn_inverter()
        report, problems = measure(cell, package, TECH, 125, prepared)
        self.assertEqual(problems, [])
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
        cell, package = drawn_inverter()
        report, problems = measure(cell, package, TECH, 125, prepared)
        self.assertEqual(problems, [])
        self.assertEqual(list(report.activities), ["cycling"])
        self.assertLessEqual(
            {m.worst.figure for n in report.nets for m in n.layers},
            {"average", "bidirectional"},
        )
        report, problems = check_inverter(spec, simulate=simulated)
        self.assertEqual(problems, [])
        self.assertEqual(
            summary(report).splitlines()[0],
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


if __name__ == "__main__":
    unittest.main()
