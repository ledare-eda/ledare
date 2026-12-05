# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Tests of the StrongARM's bench that its measurement types' tests don't
hold: that the late-clkb test's fixture makes clkb as late as the
requirements say, and the decisions' on time; and that the threshold's
scans take a step and an integration of their own, as the characterization
gives them, and the spec's where it gives none. No simulation. The bench's
measurements are
the types', whose tests are strongarm_offsets_test.py's and
strongarm_history_test.py's, on the bench's fixture, as its spec's tests
call them (bench_calls.py)."""

from __future__ import annotations

import unittest

from blocks.strongarm import bench_calls
from blocks.strongarm.measurements.decision_threshold import DecisionThreshold
from blocks.strongarm.measurements.decision_threshold_pb2 import (
    DecisionThresholdParameters,
)
from blocks.strongarm.strongarm_pb2 import StrongArmParameters, StrongArmRequirements
from ledare import block as block_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity, value_in
from ledare.spec import data_run, data_spec
from ledare.spec.conditions import Condition
from ledare.spec.measurements import program
from ledare.spec.measurements.framework.compile_rust import compile_responses

STRONGARM = block_lib.load("//blocks/strongarm:strongarm")
strongarm = STRONGARM.generator


class ClkbTest(unittest.TestCase):
    """The late-clkb test's fixture makes clkb late, on which no other test
    depends: without it, test_late_clkb would decide with clkb on time.
    That a cycle's energy counts the charge that clkb's source drives into
    the circuit is ComparatorCycles' (its `other_clocks`), which its tests
    hold (ledare/spec/measurements/library/comparator_cycles_test.py)."""

    def test_clkb_s_edges_are_as_late_as_the_requirements_say(self) -> None:
        found = data_spec.found_of(bench_calls.SPEC)
        for name in STRONGARM.processes:
            pdk = pdk_testing.load(name)
            params = STRONGARM.parameters(name, StrongArmParameters)
            required = STRONGARM.requirements(name, StrongArmRequirements)
            block = bench_calls.under_test(params, pdk, strongarm(params, pdk))
            condition = Condition(pdk, values=(("common_mode", 0.5, "1"),))
            late = value_in(required.clkb_delay_period_fraction, "1") * value_in(
                required.clock_period, "s"
            )
            for test, delay in (("test_decisions", 0.0), ("test_late_clkb", late)):
                with self.subTest(pdk=name, test=test):
                    planned = bench_calls.call(found, block, test, condition)
                    (request,) = planned.requests.requests
                    testbench = planned.compile_inputs.fixtures[
                        request.fixture
                    ].testbench
                    top_module = next(
                        m for m in testbench.modules if m.name == testbench.top
                    )
                    pulses = {
                        d.name: d.voltage_source.value.pulse
                        for d in top_module.netlist.devices
                        if d.name in ("VCLK", "VCLKB")
                    }
                    clk, clkb = pulses["VCLK"], pulses["VCLKB"]
                    self.assertAlmostEqual(
                        clkb.delay_s - clk.delay_s, delay, delta=1e-15
                    )
                    # Its complement: high while clk is low, the same edges.
                    self.assertEqual(
                        (clkb.initial, clkb.pulsed), (clk.pulsed, clk.initial)
                    )
                    self.assertEqual(
                        (clkb.rise_s, clkb.fall_s, clkb.width_s, clkb.period_s),
                        (clk.rise_s, clk.fall_s, clk.width_s, clk.period_s),
                    )


def _transient(step_s: float, stop_s: float, method: str) -> str:
    """The commands of a transient of steps of `step_s`, and at most of
    `step_s`, stopping at `stop_s`, by the integration `method`, as a deck
    writes them: the default tolerance, the method, and the analysis, each
    number as Python spells the float."""
    return (
        f"option reltol=1e-3\noption method={method}\n"
        f"tran {step_s!r} {stop_s!r} 0 {step_s!r}"
    )


class ThresholdStepTest(unittest.TestCase):
    def test_the_scans_step_and_integration(self) -> None:
        """The coarse scan, 41 cycles and a warm-up, at a 400th of the
        clock's period by the trapezoidal rule, as the spec measures it, and
        at a 1600th by Gear's integration, as the characterization may."""
        found = data_spec.found_of(bench_calls.SPEC)
        pdk = pdk_testing.load("gf180mcuD")
        params = STRONGARM.parameters(pdk.name, StrongArmParameters)
        period = value_in(
            STRONGARM.requirements(pdk.name, StrongArmRequirements).clock_period, "s"
        )
        block = bench_calls.under_test(params, pdk, strongarm(params, pdk))
        requests = bench_calls.call(
            found,
            block,
            "test_systematic_offset",
            Condition(pdk, values=(("common_mode", 0.5, "1"),)),
        )
        refined = data_run.parameters_of(requests, DecisionThresholdParameters)
        refined.max_step.CopyFrom(Quantity(value=period / 1600, unit="s"))
        refined.gear = True
        cases = [
            (requests, _transient(period / 400, period * 42, "trap")),
            (
                data_run.with_parameters(requests, refined),
                _transient(period / 1600, period * 42, "gear"),
            ),
        ]
        for given, transient in cases:
            with self.subTest(transient=transient):
                (response,) = compile_responses(
                    given.compile_inputs,
                    program.respond(DecisionThreshold(), given.requests),
                    simulation=given.simulation,
                ).responses
                (simulation,) = response.planned.simulations
                self.assertEqual(list(simulation.session.commands), [transient])
                # And the solver's deck runs it: the session's commands are
                # what the deck compiler records of it, apart from the deck.
                self.assertEqual(
                    simulation.request.deck.count(f"\ndestroy all\n{transient}\n"), 1
                )


if __name__ == "__main__":
    unittest.main()
