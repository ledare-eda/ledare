"""Monte Carlo simulation through conditions, on GF180MCU (fast to simulate)."""

from __future__ import annotations

import unittest

from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import Block, testbench
from ic.ledare.spec.conditions import monte_carlo, nominal
from ic.ledare.spec.spec import evaluate


def _pair_bench(pdk: pdk_lib.Pdk) -> Block:
    """Two identical NMOS transistors with the same bias."""
    core = pdk.device_class("core")
    device = core.nmos(w=1000, l=500)
    return testbench(
        """
   *-pVDn-*      *-pVGn-*
   |      |      |      |
  [d]   [gnd]   [g]   [gnd]

 M1(d   g   s     b)
    |   |   |     |
   [d] [g] [gnd] [gnd]

 M2(d   g   s     b)
    |   |   |     |
   [d] [g] [gnd] [gnd]
""",
        {
            "VD": parts.vsource(1.65),
            "VG": parts.vsource(1.0),
            "M1": device,
            "M2": device,
        },
    )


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
        simulator = samples[1].simulator
        self.assertEqual(simulator.seed, 2)
        self.assertEqual(simulator.params, (("sw_stat_mismatch", "1"),))

    def test_samples_vary_and_repeat(self) -> None:
        samples = self.nominal.monte_carlo(4)
        currents = evaluate(
            lambda c: c.simulator.op(_pair_bench(c.pdk)).scalar_i("VD"), samples
        )
        nominal_current = self.nominal.simulator.op(_pair_bench(self.pdk)).scalar_i(
            "VD"
        )
        # Mismatch changes the total current from sample to sample...
        self.assertEqual(len(set(currents)), 4)
        self.assertTrue(all(abs(c / nominal_current - 1) < 0.2 for c in currents))
        # ...and the same sample gives the same result.
        again = evaluate(
            lambda c: c.simulator.op(_pair_bench(c.pdk)).scalar_i("VD"), samples
        )
        self.assertEqual(currents, again)


if __name__ == "__main__":
    unittest.main()
