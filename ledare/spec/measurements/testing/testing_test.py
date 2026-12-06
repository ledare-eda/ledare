# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The facade's simulations: each simulated every time into a session of its
own among the directories that the process keeps, readable in the test's
process (`results_of`), and a plan's deck changed under its session's digest
simulated, and refused, rather than another's result reused."""

from __future__ import annotations

import unittest

from ledare.circuit import circuit_pb2
from ledare.pdk import testing as pdk_testing
from ledare.sim import kernel
from ledare.spec.conditions import nominal
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework.measured import compiled
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.measurement_type import Op, Simulation
from ledare.spec.measurements.protocol import simulation_proto
from ledare.spec.measurements.testing import testing


def _divider() -> testing.Block:
    """VIN of 1.5 V into two equal resistors, `out` between them."""
    netlist = testing.Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VIN", testing.parts.vsource(1.5), p="in", n="gnd")
    netlist.add("R1", testing.parts.resistor(1e3), a="in", b="out")
    netlist.add("R2", testing.parts.resistor(1e3), a="out", b="gnd")
    return netlist.build("divider", [testing.ground("gnd")])


def _planned(bench: testing.Block) -> protocol_pb2.PlannedSimulation:
    """An operating point of `bench`, compiled at the facade's PDK's nominal
    condition."""
    (condition,) = nominal.resolve(pdk_testing.load("gf180mcuD"))
    (planned,) = compiled(
        fixture_proto(bench),
        [simulation_proto(Simulation(analyses=(Op(),)))],
        condition,
    )
    return planned


class SimulateTest(unittest.TestCase):
    def test_each_simulation_of_one_plan_is_its_own_session(self) -> None:
        """One plan simulated twice gives two sessions, each read in the
        test's process."""
        bench = _divider()
        planned = _planned(bench)
        (first,) = testing.simulate([planned], bench)
        (second,) = testing.simulate([planned], bench)
        self.assertNotEqual(
            first.analyses[0].plot.session, second.analyses[0].plot.session
        )
        for result in (first, second):
            (op,) = testing.results_of([result]).sessions[0]
            self.assertAlmostEqual(op.scalar_v("out"), 0.75, places=9)

    def test_a_deck_changed_under_its_sessions_digest_is_simulated(self) -> None:
        """A plan whose deck is changed to text that ngspice refuses, its
        session's digest kept, fails, though that session was simulated
        before."""
        bench = _divider()
        planned = _planned(bench)
        testing.simulate([planned], bench)
        changed = protocol_pb2.PlannedSimulation()
        changed.CopyFrom(planned)
        changed.request.deck = "not a deck\n"
        with self.assertRaises(kernel.SimulationError):
            testing.simulate([changed], bench)


if __name__ == "__main__":
    unittest.main()
