"""Tests of the StrongARM's bench and spec that its measurement types'
tests don't hold: that the bench makes clkb as late as it is told, and
that the spec's systematic offset holds both ends of the threshold's
bracket and its width. The bench's measurements are the types', whose
tests are strongarm_offsets_test.py's, on the bench's fixture, and
strongarm_types_test.py's, which hold the bench to them."""

from __future__ import annotations

import unittest
from dataclasses import replace

from blocks.strongarm import strongarm_parameters
from blocks.strongarm.strongarm import strongarm
from blocks.strongarm.strongarm_bench import StrongArmBench, offset_bracket
from blocks.strongarm.strongarm_spec import StrongArmSpec
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import value_in
from ledare.spec.conditions import Condition, nominal
from ledare.spec.spec import record


def _spec(pdk_name: str) -> tuple[StrongArmSpec, Condition]:
    """The spec of the parameter files' schematic, and the nominal
    condition."""
    params = strongarm_parameters.parameters(pdk_name)
    pdk = pdk_lib.load(pdk_name)
    (condition,) = nominal.resolve(pdk)
    requirements = strongarm_parameters.requirements(pdk_name)
    spec = StrongArmSpec(strongarm(params, pdk), pdk, params, requirements=requirements)
    return spec, condition


class ClkbTest(unittest.TestCase):
    """The late-clkb test's bench makes clkb late, on which no other test
    depends: without it, test_late_clkb would decide with clkb on time.
    That a cycle's energy counts the charge that clkb's source drives into
    the circuit is ComparatorCycles' (its `other_clocks`), which its tests
    hold (ledare/spec/measurements/comparator_cycles_test.py), and the
    bench's reading to it (strongarm_types_test.py)."""

    def _bench(self, delay: float) -> StrongArmBench:
        pdk = pdk_lib.load("sky130A")
        requirements = strongarm_parameters.requirements(pdk.name)
        (condition,) = nominal.resolve(pdk)
        return StrongArmBench(
            strongarm(strongarm_parameters.parameters(pdk.name), pdk),
            condition,
            value_in(requirements.clock_period, "s"),
            load_farads=value_in(requirements.load, "F"),
            clkb_delay_s=delay,
        )

    def test_clkb_s_edges_are_as_late_as_the_bench_says(self) -> None:
        for delay in (0.0, 10e-12):
            with self.subTest(delay=delay):
                module = self._bench(delay).clocked_testbench([5e-3, -5e-3], 0.9).module
                pulses = {
                    d.name: d.voltage_source.value.pulse
                    for d in module.netlist.devices
                    if d.name in ("VCLK", "VCLKB")
                }
                clk, clkb = pulses["VCLK"], pulses["VCLKB"]
                self.assertAlmostEqual(clkb.delay_s - clk.delay_s, delay, delta=1e-15)
                # Its complement: high while clk is low, the same edges.
                self.assertEqual((clkb.initial, clkb.pulsed), (clk.pulsed, clk.initial))
                self.assertEqual(
                    (clkb.rise_s, clkb.fall_s, clkb.width_s, clkb.period_s),
                    (clk.rise_s, clk.fall_s, clk.width_s, clk.period_s),
                )


class SystematicOffsetTest(unittest.TestCase):
    def test_spec_uses_both_endpoints_and_reports_lost_precision(self) -> None:
        spec, condition = _spec("gf180mcuD")
        condition = replace(condition, values=(("common_mode", 0.5, "1"),))
        cases = [
            (offset_bracket(1.35e-3, 1.45e-3), []),
            # Midpoint 1.45 mV is inside 1.5 mV, but the bracket is not.
            (offset_bracket(1.35e-3, 1.55e-3), ["threshold_upper"]),
            # A midpoint of zero does not hide a wide metastable gap.
            (offset_bracket(-0.2e-3, 0.2e-3), ["threshold_half_width"]),
        ]
        for bracket, failed in cases:
            with self.subTest(bracket=bracket):
                recording = record("test_systematic_offset", condition)
                spec.test_systematic_offset(condition, bracket)
                self.assertEqual(
                    [m.label for m in recording.measurements if not m.passed], failed
                )


if __name__ == "__main__":
    unittest.main()
