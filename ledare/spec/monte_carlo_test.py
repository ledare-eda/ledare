# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Monte Carlo simulation through conditions, on GF180MCU (fast to simulate)."""

from __future__ import annotations

import unittest

from ledare.circuit import circuit_pb2
from ledare.parallel import map_conditions
from ledare.pdk import pdk as pdk_lib
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim import simulator as simulation
from ledare.spec.conditions import (
    Condition,
    _monte_carlo_conditions,
    monte_carlo,
    nominal,
)


def _pair_bench(pdk: pdk_lib.Pdk) -> Block:
    """Two identical NMOS transistors with the same bias."""
    core = pdk.device_class("core")
    device = core.nmos(w=1000, l=500)
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VD", parts.vsource(1.65), p="d", n=GROUND)
    netlist.add("VG", parts.vsource(1.0), p="g", n=GROUND)
    netlist.add("M1", device, d="d", g="g", s=GROUND, b=GROUND)
    netlist.add("M2", device, d="d", g="g", s=GROUND, b=GROUND)
    return netlist.build("testbench", [ground(GROUND)])


class MonteCarloTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        (self.nominal,) = nominal.resolve(self.pdk)

    def test_conditions(self) -> None:
        samples = list(monte_carlo(3).resolve(self.pdk))
        self.assertEqual([s.sample for s in samples], [1, 2, 3])
        self.assertTrue(all(s.mismatch and not s.process for s in samples))
        self.assertEqual(
            samples[0].describe(), "tt, 27 °C, vdd 3.3 V, mismatch sample 1"
        )
        simulator = samples[1]._simulator
        self.assertEqual(simulator.params, (("sw_stat_mismatch", "1"),))
        # Both PDKs simulate eight samples per session.
        self.assertEqual(
            (simulator.seed, simulator.session_seeds), (2, tuple(range(1, 9)))
        )
        sky130 = pdk_lib.load("sky130A")
        tenth = list(monte_carlo(10).resolve(sky130))[9]._simulator
        self.assertEqual((tenth.seed, tenth.session_seeds), (10, tuple(range(9, 17))))
        # A descriptor that sets no session simulates one sample per session.
        descriptor = type(self.pdk.descriptor)()
        descriptor.CopyFrom(self.pdk.descriptor)
        descriptor.simulation.ClearField("monte_carlo_session")
        alone = list(monte_carlo(3).resolve(pdk_lib.Pdk(descriptor)))[1]._simulator
        self.assertEqual((alone.seed, alone.session_seeds), (2, (2,)))

    def test_samples_vary_and_repeat(self) -> None:
        samples = _monte_carlo_conditions(self.nominal, 4)
        currents = map_conditions(
            lambda c: c._simulator.op(_pair_bench(c.pdk)).scalar_i("VD"), samples
        )
        nominal_current = self.nominal._simulator.op(_pair_bench(self.pdk)).scalar_i(
            "VD"
        )
        # Mismatch changes the total current from sample to sample...
        self.assertEqual(len(set(currents)), 4)
        self.assertTrue(all(abs(c / nominal_current - 1) < 0.2 for c in currents))
        # ...and the same sample gives the same result, in a new session.
        simulation.clear_cache()
        again = map_conditions(
            lambda c: c._simulator.op(_pair_bench(c.pdk)).scalar_i("VD"), samples
        )
        self.assertEqual(currents, again)

    def test_session_samples_are_deterministic(self) -> None:
        """On SKY130, samples share ngspice sessions. A sample simulated on
        its own gets the same random values as in a batch."""
        sky130 = pdk_lib.load("sky130A")
        (nominal_sky130,) = nominal.resolve(sky130)
        samples = _monte_carlo_conditions(nominal_sky130, 3)

        def current(condition: Condition) -> float:
            bench = _pair_bench(condition.pdk)
            return condition._simulator.op(bench).scalar_i("VD")

        batch = map_conditions(current, samples)
        self.assertEqual(len(set(batch)), 3)
        simulation.clear_cache()
        self.assertEqual(current(samples[2]), batch[2])


if __name__ == "__main__":
    unittest.main()
