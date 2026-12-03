# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`sessions.simulated` holds a session to what ngspice read back of
Ledare's estimate of each finger's stress of every seed that it simulated,
not only of the seed that the call asked for: of a GF180MCU Monte Carlo
session of seeds 1 to 8, compiled for seed 1, a read-back of seed 8 that
doesn't read fails the call, where the pool's check of a session of its own
seed alone passes it. One simulation."""

from __future__ import annotations

import shutil
import tempfile
import unittest
from collections.abc import Mapping
from pathlib import Path

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import stress_estimates
from ledare.pdk import testing as pdk_testing
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Netlist, ground
from ledare.sim import kernel, readback, session_pb2
from ledare.spec import preparation
from ledare.spec.conditions import _monte_carlo_conditions, nominal
from ledare.spec.measurements.framework import sessions
from ledare.spec.measurements.framework.measured import compiled
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.measurement_type import Op, Simulation
from ledare.spec.measurements.protocol import simulation_proto


class SessionsTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.pdk = pdk_testing.load("gf180mcuD")
        (condition,) = nominal.resolve(cls.pdk)
        (sample,) = _monte_carlo_conditions(condition, 1)
        core = cls.pdk.device_class("core")
        bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        bench.add("VD", parts.vsource(1.65), p="d", n=GROUND)
        bench.add("VG", parts.vsource(1.0), p="g", n=GROUND)
        bench.add("M1", core.nmos(w=1000, l=500), d="d", g="g", s=GROUND, b=GROUND)
        cls.fixture = fixture_proto(bench.build("testbench", [ground(GROUND)]))
        cls.planned = compiled(
            cls.fixture, [simulation_proto(Simulation(analyses=(Op(),)))], sample
        )
        (simulation,) = cls.planned
        ngspice, environment = kernel.ngspice()
        cls.session = Path(tempfile.mkdtemp(prefix="sessions-test-"))
        cls.addClassCleanup(shutil.rmtree, cls.session)
        cls.result = kernel.execute(
            simulation.request,
            pdk_lib.mismatch_root(cls.pdk),
            ngspice,
            environment,
            timeout=300,
            directory=cls.session,
        )

    def _result(self, corrupted: str = "") -> session_pb2.SessionResult:
        """The session's protobuf, its text outputs, with the output
        `corrupted` written over."""
        result = session_pb2.SessionResult()
        result.CopyFrom(self.result)
        for wave in result.waveforms:
            if wave.name == corrupted:
                wave.raw = b"corrupted\n"
        return result

    def _simulated(self, corrupted: str = "") -> None:
        def execute(
            request: session_pb2.SessionRequest,
            model_root: Path,
            ngspice: str,
            environment: Mapping[str, str],
            *,
            timeout: int | None,
            directory: Path,
        ) -> session_pb2.SessionResult:
            # The session's files, as the kernel wrote them, its protobuf
            # with the output `corrupted` written over.
            for found in self.session.iterdir():
                shutil.copyfile(found, directory / found.name)
            result = self._result(corrupted)
            (directory / kernel.SESSION).write_bytes(
                result.SerializeToString(deterministic=True)
            )
            return result

        sessions.simulated(
            self.planned,
            self.fixture,
            self.pdk,
            self.pdk.descriptor,
            "the call",
            execute=execute,
            timeout=300,
        )

    def test_the_session_is_of_eight_seeds_that_read_back(self) -> None:
        (simulation,) = self.planned
        session = simulation.session
        self.assertEqual((session.seed, session.read_back), (1, "show"))
        names = [output.name for output in simulation.request.outputs]
        self.assertEqual(preparation.seeds(names), list(range(1, 9)))
        self.assertIn("stress_8.show", names)
        self._simulated()

    def test_a_read_back_of_another_seed_that_doesnt_read_fails(self) -> None:
        with self.assertRaises(readback.ReadbackError) as raised:
            self._simulated("stress_8.show")
        (simulation,) = self.planned
        self.assertTrue(
            str(raised.exception).startswith(
                f"the call: session {simulation.session.digest}: "
            ),
            raised.exception,
        )
        self.assertIn("stress_8.show", str(raised.exception))

    def test_the_pools_check_of_its_own_seed_reads_none_other(self) -> None:
        (simulation,) = self.planned
        preparation.check_read_back(
            simulation.session,
            [simulation.stressed],
            {w.name: w.raw for w in self._result("stress_8.show").waveforms},
            lambda: stress_estimates.coefficients(self.pdk),
            "a pool's invocation",
        )


if __name__ == "__main__":
    unittest.main()
