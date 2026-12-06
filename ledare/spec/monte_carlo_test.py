# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Monte Carlo simulation through conditions, on GF180MCU (fast to
simulate): each sample compiled by the deck compiler (ledare/toolbox/ngspice/compile)
in its session, and simulated by the solver."""

from __future__ import annotations

import dataclasses
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from ledare.circuit import circuit_pb2
from ledare.parallel import map_conditions
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import simulator_facts_pb2
from ledare.pdk import testing as pdk_testing
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim import kernel, session_cache
from ledare.spec.conditions import (
    Condition,
    _monte_carlo_conditions,
    monte_carlo,
    nominal,
)
from ledare.spec.measurements.framework.measured import Alone, alone, analysed, compiled
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.measurement_type import Op, Simulation
from ledare.spec.measurements.protocol import simulation_proto
from ledare.toolbox.ngspice import simulation as simulation_lib
from ledare.toolbox.ngspice import simulation_pb2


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


def _compiled(condition: Condition) -> Alone:
    """The operating point of the pair at `condition`, compiled by the PDK's
    compile program: its session's request and its member."""
    (planned,) = compiled(
        fixture_proto(_pair_bench(condition.pdk)),
        [simulation_proto(Simulation(analyses=(Op(),)))],
        condition,
    )
    return alone(planned, condition.pdk)


def _seeds(compiled_: Alone) -> tuple[int, ...]:
    """The seeds of the session that simulates `compiled_`, in their order,
    as its deck sets them, which its member states too: a member that deals
    none states 0 alone (index.proto's `Member.seeds`), which no deck sets."""
    seeds = tuple(
        int(line.split()[1])
        for line in compiled_.request.deck.splitlines()
        if line.startswith("setseed ")
    )
    stated = tuple(compiled_.member.seeds)
    assert seeds == (() if stated == (0,) else stated), (seeds, stated)
    return seeds


def _mismatch(compiled_: Alone) -> bool:
    """Whether `compiled_`'s session simulates with the models that deal
    mismatch."""
    return compiled_.member.set == "mismatch"


def _current(condition: Condition, solve: kernel.Solve = kernel.solve) -> float:
    """The pair's drain current at `condition`, solved by `solve`."""
    (result,) = analysed(_pair_bench(condition.pdk), [Op()], condition, solve=solve)
    return result.scalar_i("VD")


class MonteCarloTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load("gf180mcuD")
        (self.nominal,) = nominal.resolve(self.pdk)

    def test_conditions(self) -> None:
        samples = list(monte_carlo(3).resolve(self.pdk))
        self.assertEqual([s.sample for s in samples], [1, 2, 3])
        self.assertTrue(all(s.mismatch and not s.process for s in samples))
        self.assertEqual(
            samples[0].describe(), "tt, 27 °C, vdd 3.3 V, mismatch sample 1"
        )
        planned = _compiled(samples[1])
        # The PDK's parameters that draw mismatch, and none of process.
        self.assertEqual(
            [
                line
                for line in planned.request.deck.splitlines()
                if line.startswith(".param ") and not line.startswith(".param ledare_")
            ],
            [".param sw_stat_mismatch=1"],
        )
        # Both PDKs simulate eight samples per session.
        self.assertEqual(
            (planned.located.seed, _seeds(planned)), (2, tuple(range(1, 9)))
        )
        sky130 = pdk_testing.load("sky130A")
        tenth = _compiled(list(monte_carlo(10).resolve(sky130))[9])
        self.assertEqual((tenth.located.seed, _seeds(tenth)), (10, tuple(range(9, 17))))
        # A configuration that sets no session simulates one sample per
        # session, which its facts state.
        simulation = simulation_pb2.Simulation()
        simulation.CopyFrom(simulation_lib.simulation_of(self.pdk))
        simulation.ClearField("monte_carlo_session")
        unbatched = simulation_lib.with_simulation(
            dataclasses.replace(
                self.pdk, _facts=simulator_facts_pb2.SimulatorFacts(samples=1)
            ),
            simulation,
        )
        second = list(monte_carlo(3).resolve(unbatched))[1]
        self.assertEqual(second.monte_carlo_session, (1, 0))
        single = _compiled(second)
        self.assertEqual((single.located.seed, _seeds(single)), (2, (2,)))

    def test_a_sky130_population_in_whole_sessions_of_its_seeds(self) -> None:
        """Replaces preparation_test.py's
        `test_sky130_population_preserves_complete_seed_sessions`: the
        nominal condition and a population of twelve samples on SKY130,
        compiled, are as preparation.py's catalog planned them on main
        1a0236c7b, recorded there: each sample its own seed, 1 to 12, with
        the models that deal mismatch; samples 1 to 8 in one session of
        seeds 1 to 8 and samples 9 to 12 in one of seeds 9 to 16, whole, as
        the PDK takes sessions of eight; three requests in all, the
        nominal's of no seed."""
        sky130 = pdk_testing.load("sky130A")
        (nominal_sky130,) = nominal.resolve(sky130)
        samples = _monte_carlo_conditions(nominal_sky130, 12)
        alike, *planned = [_compiled(c) for c in (nominal_sky130, *samples)]
        self.assertEqual(
            [(p.located.seed, _mismatch(p)) for p in planned],
            [(k, True) for k in range(1, 13)],
        )
        self.assertEqual((_mismatch(alike), _seeds(alike)), (False, ()))
        sessions: dict[str, tuple[int, ...]] = {}
        for p in planned:
            sessions.setdefault(p.member.session, _seeds(p))
        self.assertEqual(
            [p.member.session for p in planned],
            [planned[0].member.session] * 8 + [planned[8].member.session] * 4,
        )
        self.assertEqual(
            list(sessions.values()), [tuple(range(1, 9)), tuple(range(9, 17))]
        )
        self.assertEqual(
            len({alike.member.session, *(p.member.session for p in planned)}), 3
        )

    def test_samples_vary_and_repeat(self) -> None:
        samples = _monte_carlo_conditions(self.nominal, 4)
        currents = map_conditions(_current, samples)
        nominal_current = _current(self.nominal)
        # Mismatch changes the total current from sample to sample...
        self.assertEqual(len(set(currents)), 4)
        self.assertTrue(all(abs(c / nominal_current - 1) < 0.2 for c in currents))
        # ...and the same sample gives the same result, simulated again.
        again = map_conditions(_current, samples)
        self.assertEqual(currents, again)

    def test_session_samples_are_deterministic(self) -> None:
        """On SKY130, samples share ngspice sessions: three samples read
        their values of one simulation of their session, shared as a run
        shares it (ledare/sim/session_cache.py); and a sample whose session
        is simulated again, alone, gets the same random values."""
        sky130 = pdk_testing.load("sky130A")
        (nominal_sky130,) = nominal.resolve(sky130)
        samples = _monte_carlo_conditions(nominal_sky130, 3)
        with (
            tempfile.TemporaryDirectory() as directory,
            mock.patch.object(kernel, "solve", wraps=kernel.solve) as executed,
        ):
            session_cache.share(Path(directory))
            try:
                batch = map_conditions(
                    lambda c: _current(c, session_cache.solve), samples
                )
            finally:
                session_cache.share(None)
        self.assertEqual(executed.call_count, 1)
        self.assertEqual(len(set(batch)), 3)
        self.assertEqual(_current(samples[2]), batch[2])


if __name__ == "__main__":
    unittest.main()
