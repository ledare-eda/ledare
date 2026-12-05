# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests what the electromigration check's pool simulates, as the pool
rules that a block's are plan, simulate and read it (fixture_pools.bzl),
of the inverter of Ledare's electromigration tests at every MOSFET corner
with every passive corner and each supply of its use (inverter_pools.py's
`biased` and `logic`, the targets `<case>_gf180mcuD_pool`):
its DC state's currents, the first and last conditions' each terminal's
within 1 pA of the currents that the Python's operating point gave in
process, recorded (testdata/simulated_midway_gf180mcuD.readings.txtpb),
which the check's report carries through the layout, and its terminals'
voltages; and its activity's terminals' currents
and voltages over its period, which the target's test passes. What the
readings' program writes of a pool is its own tests'
(ledare/signoff/measure/pool_readings_tests.rs)."""

from __future__ import annotations

import subprocess
import tempfile
import unittest
from pathlib import Path

import numpy as np
from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.runfiles import own_path
from ledare.signoff import fixture_pools, reports_pb2
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Waveforms
from ledare.signoff.electromigration.inverter_pools import POOLS
from ledare.signoff.electromigration.testing import (
    GF180,
    TECH,
    drawn_inverter,
    layer_of,
)
from ledare.signoff.electromigration.use import conditions_of
from ledare.signoff.readings import Readings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.toolbox.signoff.electromigration.check import measure_target

TARGET = "//t:inverter"

# The package of the pools' targets.
_PACKAGE = "ledare/signoff/electromigration"

# The period of the inverter's input in its activity, and the load that it
# drives there, as its bench states them (ledare/signoff/fixture_specs,
# inverter.bench and inverter_logic.spec).
PERIOD_S = 2e-9
LOAD_F = 20e-15


def _tested(report: reports_pb2.ElectromigrationReport) -> tuple[int, list[str]]:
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


def _read(found: dict[str, bytes], check: str) -> Readings:
    return Readings(PoolReadings.FromString(found[check]))


def _pool(case: str) -> dict[str, bytes]:
    """The readings of `case`'s pools on gf180mcuD, by check, as their
    target, `<case>_gf180mcuD_pool`, wrote them."""
    return {
        check: fixture_pools.readings(_PACKAGE, f"{case}_gf180mcuD_pool", check)
        for check in ("electromigration", "voltages")
    }


def _recorded_midway() -> Readings:
    """The inverter's devices' currents at its DC state at the first and
    the last condition of its use, as the Python's operating point gave
    them in process (operating_point.py's `device_currents`), recorded
    (ledare/signoff/record_python.py)."""
    location = own_path(
        "ledare/toolbox/signoff/electromigration/testdata/"
        "simulated_midway_gf180mcuD.readings.txtpb"
    )
    files = runfiles.Create()
    found = files.Rlocation(location) if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"{location} is not in the runfiles")
    return Readings(text_format.Parse(Path(found).read_text(), PoolReadings()))


class SimulatedTest(unittest.TestCase):
    """The inverter's DC state's and its activity's pools, each simulated
    once for both the electromigration check's currents and the voltage
    check's voltages."""

    @classmethod
    def setUpClass(cls) -> None:
        cls.biased = POOLS["biased"].spec(GF180)
        cls.logic = POOLS["logic"].spec(GF180)
        cls.found = {"biased": _pool("biased"), "logic": _pool("logic")}

    def test_a_dc_states_currents_at_every_condition(self) -> None:
        """At every MOSFET corner with every passive corner and each of the
        use's supplies, at its temperature, each device's terminals'
        currents, which add up to nothing, and at the first and the last
        condition are, each within 1 pA, those that the Python's operating
        point gave in process, recorded; both supplies carry what flows
        through the inverter, the most at the fast corner and the highest
        supply, where the report names its wires' worst, with the typical
        passives, as the inverter has no resistor, so that every passive
        corner gives the same."""
        conditions = conditions_of(self.biased, TECH, TARGET)
        self.assertEqual(len(conditions), 75)
        prepared = _read(self.found["biased"], "electromigration").currents()
        self.assertEqual(
            list(prepared), [At("midway", c.describe()) for c in conditions]
        )
        through: dict[At, float] = {}
        for at, found in prepared.items():
            assert not isinstance(found, Waveforms)
            self.assertEqual(set(found), {"MP", "MN"})
            for device, terminals in found.items():
                total = sum(terminals.values())
                size = sum(abs(value) for value in terminals.values())
                self.assertLessEqual(abs(total), 1e-6 * size + 1e-12, (at, device))
            through[at] = found["MN"]["d"]
        recorded = _recorded_midway().currents()
        self.assertEqual(
            list(recorded),
            [At("midway", c.describe()) for c in (conditions[0], conditions[-1])],
        )
        for at, direct in recorded.items():
            assert not isinstance(direct, Waveforms)
            found = prepared[at]
            assert not isinstance(found, Waveforms)
            self.assertEqual(set(found), set(direct))
            for device, terminals in direct.items():
                self.assertEqual(set(found[device]), set(terminals))
                for terminal, amperes in terminals.items():
                    with self.subTest(at=at, device=device, terminal=terminal):
                        self.assertAlmostEqual(
                            found[device][terminal], amperes, delta=1e-12
                        )
        most = max(through, key=lambda at: through[at])
        self.assertEqual(most.condition, "ff, 125 °C, vdd 3.63 V")
        nominal = At("midway", conditions[1].describe())
        self.assertEqual(nominal.condition, "tt, 125 °C, vdd 3.3 V")
        self.assertGreater(through[most], 1.1 * through[nominal])
        cell, package = drawn_inverter()
        report = measure_target(
            cell, package, TECH, _read(self.found["biased"], "electromigration"), TARGET
        )
        self.assertEqual(report.error, "")
        amperes = {net.net: net.amperes for net in report.nets}
        self.assertAlmostEqual(amperes["vdd"] / through[most], 1, places=3)
        self.assertAlmostEqual(amperes["vss"] / through[most], 1, places=3)
        worst = layer_of(report, "vdd", "m1").worst
        self.assertEqual(worst.condition, most.condition)

    def test_a_dc_states_terminals_voltages(self) -> None:
        """The DC state's pool keeps each terminal's voltage, which the held
        devices' stage held it at, beside its current: at each condition, the
        inverter's input at half the supply, both sources on the rails, and
        both drains on its output."""
        conditions = conditions_of(self.biased, TECH, TARGET)
        found = _read(self.found["biased"], "voltages").voltages()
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

    def test_an_activitys_terminals_voltages(self) -> None:
        """The activity's pool keeps each terminal's voltage at each time of
        the period, at the times of its currents: the inverter's sources and
        bodies on the rails, its gates following the input's source from
        rail to rail, and its drains on its output, which an ideal edge kicks
        beyond the rails through the gates' overlap; at the use's first two
        conditions."""
        conditions = conditions_of(self.logic, TECH, TARGET)
        currents = _read(self.found["logic"], "electromigration").currents()
        found = _read(self.found["logic"], "voltages").voltages()
        self.assertEqual(
            list(found.periods), [At("cycling", c.describe()) for c in conditions]
        )
        self.assertEqual(found.states, {})
        for condition in conditions[:2]:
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

    def test_an_activitys_currents_at_every_condition(self) -> None:
        """The inverter's input cycling, at every MOSFET corner with every
        passive corner and each of the use's supplies: the devices placed in
        the testbench, each terminal through a 0 V source, give each
        terminal's current over the transient's last period, whose
        terminals' currents add up to nothing, device by device; vdd carries
        at least the load's charge each period, the most at the highest
        supply. The layout carries them with nothing left over, and the
        target's test passes the report, as the tests' program judges it."""
        conditions = conditions_of(self.logic, TECH, TARGET)
        self.assertEqual(len(conditions), 75)
        prepared = _read(self.found["logic"], "electromigration").currents()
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
        report = measure_target(
            cell, package, TECH, _read(self.found["logic"], "electromigration"), TARGET
        )
        self.assertEqual(report.error, "")
        self.assertEqual(list(report.activities), ["cycling"])
        self.assertLessEqual(
            {m.worst.figure for n in report.nets for m in n.layers},
            {"average", "bidirectional"},
        )
        status, said = _tested(report)
        self.assertEqual(status, 0, said)
        self.assertTrue(said[0].startswith("Report: "), said)
        self.assertEqual(
            said[1],
            f"Electromigration of {cell.name} on gf180mcuD, at a junction of "
            "125 °C, held to the limits of 125 °C; the activity cycling at tt, "
            "ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 125 °C, vdd 2.97, "
            "3.3 and 3.63 V",
        )


if __name__ == "__main__":
    unittest.main()
