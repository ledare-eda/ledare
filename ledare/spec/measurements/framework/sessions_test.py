# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`sessions.simulated` holds a session to what its read-backs found of
every seed that it simulated, not only of the seed that the call asked for:
of a GF180MCU Monte Carlo session of seeds 1 to 8, compiled for seed 1, a
record of seed 8 that its solve program couldn't read fails the call, in its
words, named by the member's key, where the pool's check of a simulation
reads its own seed's alone (ledare/spec/runner/stages_tests.rs). One
session, simulated once and its result kept."""

from __future__ import annotations

import shutil
import tempfile
import unittest
from collections.abc import Mapping, Sequence
from pathlib import Path

from ledare.circuit import circuit_pb2
from ledare.pdk import testing as pdk_testing
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Netlist, ground
from ledare.sim import kernel, readback, session_pb2
from ledare.spec.conditions import _monte_carlo_conditions, nominal
from ledare.spec.measurements.framework import measured, sessions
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
        cls.planned = measured.compiled(
            cls.fixture, [simulation_proto(Simulation(analyses=(Op(),)))], sample
        )
        (simulation,) = cls.planned
        cls.alone = measured.alone(simulation, cls.pdk)
        cls.kept = Path(tempfile.mkdtemp(prefix="sessions-test-"))
        cls.addClassCleanup(shutil.rmtree, cls.kept)

    def _simulated(self, corrupted: int | None = None) -> None:
        """The call's simulations simulated in process, its session solved
        once and its files kept, of which every later call reads a copy, the
        record of seed `corrupted` one that the solve program couldn't read
        where it is given."""
        names = {covered.seed: covered.record for covered in self.alone.member.records}

        def solve(
            request: bytes,
            plots: Sequence[str],
            model_root: Path,
            ngspice: str,
            environment: Mapping[str, str],
            *,
            timeout: int | None,
            directory: Path,
            program: str | None = None,
        ) -> session_pb2.SessionResult:
            kept = self.kept / "session"
            if not kept.exists():
                kernel.solve(
                    request,
                    plots,
                    model_root,
                    ngspice,
                    environment,
                    timeout=timeout,
                    directory=kept,
                    program=program,
                )
            directory.mkdir()
            for found in kept.iterdir():
                shutil.copyfile(found, directory / found.name)
            result = session_pb2.SessionResult.FromString(
                (directory / kernel.SESSION).read_bytes()
            )
            for record in result.records:
                if corrupted is not None and record.name == names[corrupted]:
                    record.unread = f"stress_{corrupted}.show: corrupted"
            (directory / kernel.SESSION).write_bytes(
                result.SerializeToString(deterministic=True)
            )
            return result

        sessions.simulated(self.planned, self.pdk, "the call", solve=solve, timeout=300)

    def test_the_session_is_of_eight_seeds_that_read_back(self) -> None:
        member, located = self.alone.member, self.alone.located
        self.assertEqual((located.seed, member.set), (1, "mismatch"))
        self.assertEqual(list(member.seeds), list(range(1, 9)))
        self.assertEqual(
            sorted(covered.seed for covered in member.records), list(range(1, 9))
        )
        self.assertTrue(member.HasField("whole"))
        names = [output.name for output in self.alone.request.outputs]
        self.assertIn("stress_8.show", names)
        self._simulated()

    def test_a_record_of_another_seed_that_doesnt_read_fails(self) -> None:
        with self.assertRaises(readback.ReadbackError) as raised:
            self._simulated(8)
        self.assertEqual(
            str(raised.exception),
            f"the call: session {self.alone.member.key}: stress_8.show: corrupted",
        )


if __name__ == "__main__":
    unittest.main()
