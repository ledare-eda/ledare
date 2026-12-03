# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests stages.py, the loop of a pool's stages in process, on stages that
the Python catalog planned, recorded (recorded_plans.py): the files under
the pool's names, the merged sessions simulated once each with their
models, a later stage's request of an earlier stage's session not
simulated again, each invocation of a shared session reading its own
value, a failed session of several naming its invocations, and what the
loop refuses; and the recording's refusals of what it doesn't hold."""

from __future__ import annotations

import hashlib
import re
import struct
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch

from ledare.pdk import pdk as pdk_lib
from ledare.runfiles import own_path
from ledare.sim import kernel, session_pb2, session_testing
from ledare.spec import (
    measurement_pb2,
    preparation_pb2,
    recorded_plans,
    recorded_plans_pb2,
    stages,
)


def _raw(value: float) -> bytes:
    """An operating point's plot, as the kernel writes it."""
    return (
        b"Title: test\nPlotname: Operating Point\nFlags: real\n"
        b"No. Variables: 1\nNo. Points: 1\nVariables:\n\t0\tv(value)\tvoltage\nBinary:\n"
        + struct.pack("<d", value)
    )


def _analyses(request: session_pb2.SessionRequest) -> int:
    """How many of `request`'s outputs are its analyses' plots,
    `[m<k>_]<seed>_<index>.raw`, beside its captures of its operating point
    and its read-backs of ngspice's instances."""
    return sum(
        re.fullmatch(r"(m\d+_)?\d+_\d+\.raw", output.name) is not None
        for output in request.outputs
    )


def _numbered(
    request: session_pb2.SessionRequest, directory: Path
) -> session_pb2.SessionResult:
    """A result of `request`, its session's files written in `directory` as
    the kernel writes them, whose every plot's value is the position of its
    request in a session of several, from 1 ("m0_0_0.raw": 1), or 9, and
    whose read-backs list no instance, as `_result`'s; its protobuf."""
    session_testing.write_session(
        directory,
        kernel.digest(request),
        {
            output.name: b""
            if output.text
            else _raw(
                int(output.name[1:].split("_")[0]) + 1
                if output.name.startswith("m")
                else 9
            )
            for output in request.outputs
        },
    )
    return session_pb2.SessionResult.FromString(
        (directory / kernel.SESSION).read_bytes()
    )


# Each stage written as the Python catalog planned it of a declaration,
# recorded before step 8 of proposals/done/measurement_api.md deleted the
# catalog (testdata/stages.txtpb, recorded_plans.py), as a pool's planner
# writes each stage of its own: the
# files under the pool's names, the merged sessions simulated once each with
# their models, a later stage's request of an earlier stage's session not
# simulated again, and a failed session of several naming its invocations.
# Each recorded pool, by its declaration in the catalog's day (its benches
# were preparation_test.py's until 8c deleted them with the catalog):
#
# - sharing: four ExampleBench values, at levels 1, 2 and 3 of the nominal
#   condition, whose requests share their lines, and one at 90 °C;
# - alone: one ExampleBench value;
# - adaptive: three AdaptiveBench measurements at levels 1, 2 and 3, each
#   done in its third stage, whose requests are the first stage's;
# - same_deck: a SameDeckBench, its request simulated with the PDK's models
#   and then with the copy that deals mismatch;
# - two_levels: a TwoLevelsBench, of two requests, and an ExampleBench at
#   level 3, whose requests share their lines;
# - dealt: three DealtBench values that deal mismatch, at levels 1, 2 and 3,
#   and one at level 1 that doesn't, whose request is the first's.

_STAGES = own_path("ledare/spec/testdata/stages.txtpb")


class StagesTest(unittest.TestCase):
    recorded: recorded_plans_pb2.RecordedPools

    @classmethod
    def setUpClass(cls) -> None:
        cls.recorded = recorded_plans.load(_STAGES)

    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.addCleanup(patch.stopall)
        patch("ledare.pdk.pdk.models_root", return_value=Path("/models")).start()
        patch(
            "ledare.pdk.pdk.mismatch_root", return_value=Path("/mismatch_models")
        ).start()
        patch("ledare.sim.kernel.ngspice", return_value=("ngspice", {})).start()
        self.simulated: list[tuple[session_pb2.SessionRequest, Path]] = []

        def execute(
            request: session_pb2.SessionRequest,
            root: Path,
            *args: object,
            timeout: int,
            directory: Path,
        ) -> session_pb2.SessionResult:
            self.simulated.append((request, root))
            return _numbered(request, directory)

        self.execute = patch("ledare.sim.kernel.execute", side_effect=execute).start()

    def _run(self, pool: str, name: str, capacity: int) -> stages.Pool:
        directory = self.root / name
        directory.mkdir()
        return stages.run(
            directory, capacity, recorded_plans.planning(self.recorded, pool), self.pdk
        )

    def test_its_files_are_a_pools_and_its_sessions_simulate_once(self) -> None:
        """A one-stage pool's files under the pool's names, the requests that
        share their lines simulated in one session and the other alone, each
        once, with the PDK's models, its result under its session's name."""
        pool = self._run("sharing", "pool", 1)
        directory = self.root / "pool"
        self.assertEqual(
            sorted(path.name for path in directory.iterdir()),
            [
                "mismatch_requests_0",
                "mismatch_requests_1",
                "mismatch_results_0",
                "requests_0",
                "requests_1",
                "results_0",
                "stage_0.binpb",
                "stage_0_plan.binpb",
                "stage_0_plan_requests",
                "stage_1.binpb",
                "stage_1_plan.binpb",
                "stage_1_plan_requests",
            ],
        )
        self.assertEqual(
            pool,
            stages.Pool(
                directory / "stage_1.binpb",
                (directory / "results_0",),
                (directory / "mismatch_results_0",),
            ),
        )
        self.assertEqual(
            sorted(_analyses(request) for request, _ in self.simulated), [1, 3]
        )
        self.assertEqual({str(root) for _, root in self.simulated}, {"/models"})
        planned = preparation_pb2.Preparation.FromString(pool.manifest.read_bytes())
        self.assertEqual(
            [invocation.id for invocation in planned.invocations],
            ["bench/0", "bench/1", "bench/2", "bench/3"],
        )
        digests = [invocation.sessions[0].digest for invocation in planned.invocations]
        (session,) = planned.combined
        # The three levels of the nominal condition share a session, and the
        # one at 90 °C is alone.
        self.assertEqual(sorted(session.members), sorted(digests[:3]))
        self.assertEqual(
            sorted(path.stem for path in pool.results[0].iterdir()),
            sorted([session.digest, digests[3]]),
        )
        self.assertEqual(list(pool.mismatch_results[0].iterdir()), [])

    def test_a_later_stage_reads_a_request_of_an_earlier_stages_session(
        self,
    ) -> None:
        """Over three stages, the requests that share their lines simulate
        once, in the first stage's session, and the later stages, whose
        requests are the first's, simulate nothing: each plan carries the
        earlier stages' sessions, from which the later stages read."""
        pool = self._run("adaptive", "adaptive", 3)
        self.assertEqual([_analyses(request) for request, _ in self.simulated], [3])
        self.assertEqual(
            [len(list(path.iterdir())) for path in pool.results], [1, 0, 0]
        )
        planned = preparation_pb2.Preparation.FromString(pool.manifest.read_bytes())
        (session,) = planned.combined
        self.assertEqual(
            [
                (invocation.id, invocation.complete, invocation.stages)
                for invocation in planned.invocations
            ],
            [("bench/0", True, 3), ("bench/1", True, 3), ("bench/2", True, 3)],
        )
        self.assertEqual(
            sorted(session.members),
            sorted(invocation.sessions[0].digest for invocation in planned.invocations),
        )
        self.assertEqual(
            [path.name for path in pool.results[0].iterdir()], [session.digest]
        )
        # Each invocation read its own value of the session, its request's
        # place among the session's members, from 1, as `_numbered` made the
        # result up, which its state at its last stage holds: the value in
        # its member's output of the result that the stages after the first
        # were handed (`recorded_plans.check_handed`).
        files = pool.results[0] / session.digest
        members = list(session.members)
        for invocation in planned.invocations:
            with self.subTest(invocation=invocation.id):
                place = members.index(invocation.sessions[0].digest)
                state = measurement_pb2.NamedValue.FromString(invocation.state.payload)
                self.assertEqual(state.value, place + 1)
                plot = session_testing.plot(files / f"m{place}_0_0.arrow")
                self.assertEqual(plot.vectors["v(value)"][0], state.value)
        self.assertEqual(
            sorted(
                measurement_pb2.NamedValue.FromString(i.state.payload).value
                for i in planned.invocations
            ),
            [1.0, 2.0, 3.0],
        )

    def test_a_stage_handed_other_than_its_planners_is_refused(self) -> None:
        """A loop that hands the stages after the first no merged plan and
        no results, which the recording's planner was handed, fails at the
        first of them, naming the pool, the stage and both plans."""
        planning = recorded_plans.planning(self.recorded, "adaptive")

        def unhanded(stage: stages.Stage) -> None:
            planning(replace(stage, previous=None, results=(), mismatch_results=()))

        directory = self.root / "unhanded"
        directory.mkdir()
        with self.assertRaises(ValueError) as raised:
            stages.run(directory, 3, unhanded, self.pdk)
        expected = self.recorded.pools["adaptive"].stages[1].previous_sha256
        self.assertEqual(
            str(raised.exception),
            "stage 1 of adaptive is handed the merged plan (none), where its "
            f"planner was handed {expected}",
        )

    def test_each_session_simulates_with_its_models(self) -> None:
        """A request simulated with the PDK's models in a stage, and with the
        copy that deals mismatch in the next: each once, with its models, its
        result in its stage's directory of them."""
        pool = self._run("same_deck", "twice", 2)
        self.assertEqual(
            [str(root) for _, root in self.simulated], ["/models", "/mismatch_models"]
        )
        self.assertEqual(len({kernel.digest(r) for r, _ in self.simulated}), 1)
        self.assertEqual([len(list(path.iterdir())) for path in pool.results], [1, 0])
        self.assertEqual(
            [len(list(path.iterdir())) for path in pool.mismatch_results], [0, 1]
        )

    def test_a_failed_session_of_several_names_their_invocations(self) -> None:
        """A session of several fails each of its requests, which the error
        names by their invocations; a session of one fails in the solver's
        words alone."""
        words = "missing m1_0_0.raw"

        def failing(
            request: session_pb2.SessionRequest,
            root: Path,
            *args: object,
            timeout: int,
            directory: Path,
        ) -> session_pb2.SessionResult:
            if _analyses(request) > 1:
                raise kernel.SimulationError(words)
            return _numbered(request, directory)

        self.execute.side_effect = failing
        with self.assertRaises(kernel.SimulationError) as raised:
            self._run("sharing", "failing", 1)
        self.assertEqual(
            str(raised.exception),
            "a session of 3 requests failed, which fails each of them: "
            f"bench/0, bench/1, bench/2; {words}",
        )
        self.assertEqual(str(raised.exception.__cause__), words)

        def alone(
            request: session_pb2.SessionRequest,
            root: Path,
            *args: object,
            timeout: int,
            directory: Path,
        ) -> session_pb2.SessionResult:
            raise kernel.SimulationError(words)

        self.execute.side_effect = alone
        with self.assertRaises(kernel.SimulationError) as raised:
            self._run("alone", "alone", 1)
        self.assertEqual(str(raised.exception), words)

    def _failing_sessions_of_several(self, error: kernel.SimulationError) -> None:
        """Each session of several requests raising `error`, of every
        request's analyses; a session of one simulated, and kept with its
        models' root."""

        def failing(
            request: session_pb2.SessionRequest,
            root: Path,
            *args: object,
            timeout: int,
            directory: Path,
        ) -> session_pb2.SessionResult:
            if _analyses(request) > 1:
                raise error
            self.simulated.append((request, root))
            return _numbered(request, directory)

        self.execute.side_effect = failing

    def test_a_failed_session_names_an_invocation_once(self) -> None:
        """A session of an invocation's two requests and of another's
        request: each invocation named once, though one has two of its
        requests."""
        words = "missing m1_0_0.raw"
        self._failing_sessions_of_several(kernel.SimulationError(words))
        with self.assertRaises(kernel.SimulationError) as raised:
            self._run("two_levels", "twice", 1)
        self.assertEqual(
            str(raised.exception),
            "a session of 3 requests failed, which fails each of them: "
            f"bench/0, bench/1; {words}",
        )
        # The two requests of bench/0 are both members of that session.
        directory = self.root / "twice"
        planned = preparation_pb2.Preparation.FromString(
            (directory / "stage_0_plan.binpb").read_bytes()
        )
        (session,) = preparation_pb2.Preparation.FromString(
            (directory / "stage_0.binpb").read_bytes()
        ).combined
        first = planned.invocations[0]
        self.assertEqual(first.id, "bench/0")
        self.assertEqual(
            [found.digest in session.members for found in first.sessions],
            [True, True],
        )

    def test_a_failed_session_names_the_invocations_of_its_models(self) -> None:
        """A session of requests that the copy of the models that deals
        mismatch simulates, which fails, of which one has the digest of a
        request that the PDK's models simulate for another invocation: that
        invocation isn't named, as its session is another, which
        simulated."""
        words = "missing m1_0_0.raw"
        self._failing_sessions_of_several(kernel.SimulationError(words))
        with self.assertRaises(kernel.SimulationError) as raised:
            self._run("dealt", "models", 1)
        self.assertEqual(
            str(raised.exception),
            "a session of 3 requests failed, which fails each of them: "
            f"bench/0, bench/1, bench/2; {words}",
        )
        # bench/3's request is bench/0's, of the PDK's models, simulated
        # alone.
        directory = self.root / "models"
        planned = preparation_pb2.Preparation.FromString(
            (directory / "stage_0_plan.binpb").read_bytes()
        )
        (session,) = preparation_pb2.Preparation.FromString(
            (directory / "stage_0.binpb").read_bytes()
        ).combined
        (nominal_session,) = planned.invocations[3].sessions
        self.assertEqual(
            (nominal_session.digest, nominal_session.mismatch_models),
            (planned.invocations[0].sessions[0].digest, False),
        )
        self.assertEqual(
            (nominal_session.digest in session.members, session.mismatch_models),
            (True, True),
        )
        self.assertEqual([str(root) for _, root in self.simulated], ["/models"])

    def test_a_session_that_times_out_is_the_timeout(self) -> None:
        """A session of several that runs past its deadline: the solver's
        timeout as it raised it, its class and its words, not a failure of
        its requests."""
        words = "ngspice ran past 3600 s"
        timeout = kernel.SimulationTimeout(words)
        self._failing_sessions_of_several(timeout)
        with self.assertRaises(kernel.SimulationError) as raised:
            self._run("sharing", "timeout", 1)
        self.assertIs(raised.exception, timeout)
        self.assertEqual(str(raised.exception), words)

    def test_each_session_simulates_within_the_runs_deadline(self) -> None:
        """Replaces preparation_test.py's
        `test_local_solver_deadline_allows_existing_slow_sweeps_and_can_be_overridden`:
        every call of the solver takes the run's deadline, 3600 s unless the
        run gives its own, as 17 s here."""
        for name, options, expected in (
            ("default", {}, 3600),
            ("custom", {"timeout": 17}, 17),
        ):
            with self.subTest(name=name):
                self.execute.reset_mock()
                directory = self.root / name
                directory.mkdir()
                stages.run(
                    directory,
                    1,
                    recorded_plans.planning(self.recorded, "sharing"),
                    self.pdk,
                    **options,
                )
                self.assertEqual(
                    [call.kwargs["timeout"] for call in self.execute.call_args_list],
                    [expected, expected],
                )

    def test_a_timeout_and_a_capacity_that_arent_positive_are_refused(self) -> None:
        """Before anything is planned."""

        def unplanned(stage: stages.Stage) -> None:
            raise AssertionError("planned")

        for timeout in (0, -1):
            with self.assertRaises(ValueError) as raised:
                stages.run(self.root, 1, unplanned, self.pdk, timeout=timeout)
            self.assertEqual(
                str(raised.exception), "simulation timeout must be a positive integer"
            )
        with self.assertRaises(ValueError) as raised:
            stages.run(self.root, 0, unplanned, self.pdk)
        self.assertEqual(str(raised.exception), "invalid stage capacity")
        self.assertEqual(list(self.root.iterdir()), [])


class RecordedPlansTest(unittest.TestCase):
    """What the recording gives a stage, and what it refuses: a pool, a
    stage or a request that it doesn't hold, each in its words."""

    def setUp(self) -> None:
        self.recorded = recorded_plans.load(_STAGES)
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def test_a_stage_is_its_plan_and_its_requests_bytes(self) -> None:
        stage = self.recorded.pools["sharing"].stages[0]
        plan, requests = self.root / "plan.binpb", self.root / "requests"
        requests.mkdir()
        recorded_plans.write(self.recorded, "sharing", 0, plan, requests)
        self.assertEqual(
            plan.read_bytes(), stage.plan.SerializeToString(deterministic=True)
        )
        self.assertEqual(
            sorted(path.stem for path in requests.iterdir()), sorted(stage.requests)
        )
        self.assertEqual(len(stage.requests), 4)
        for path in requests.iterdir():
            self.assertEqual(
                kernel.digest(session_pb2.SessionRequest.FromString(path.read_bytes())),
                path.stem,
            )

    def test_a_plan_edited_or_handed_otherwise_is_refused(self) -> None:
        """A plan whose bytes aren't those that its planner wrote, as of a
        state's payload edited, refused before anything is written; a stage
        handed another merged plan, or other results, refused naming
        both."""
        plan, requests = self.root / "plan.binpb", self.root / "requests"
        requests.mkdir()
        stage = self.recorded.pools["adaptive"].stages[3]
        recorded = stage.plan_sha256
        stage.plan.invocations[0].state.payload = b"\x09" + bytes(8)
        edited = hashlib.sha256(
            stage.plan.SerializeToString(deterministic=True)
        ).hexdigest()
        with self.assertRaises(ValueError) as raised:
            recorded_plans.write(self.recorded, "adaptive", 3, plan, requests)
        self.assertEqual(
            str(raised.exception),
            f"stage 3 of adaptive's plan is {edited}, where its planner wrote "
            f"{recorded}",
        )
        self.assertFalse(plan.exists())
        # Of a stage that was handed a merged plan and one result.
        merged, results = self.root / "merged.binpb", self.root / "results_0"
        merged.write_bytes(b"merged")
        results.mkdir()
        (results / "a.binpb").write_bytes(b"a")
        sha = {
            data: hashlib.sha256(data).hexdigest() for data in (b"merged", b"a", b"b")
        }
        made_up = recorded_plans_pb2.RecordedPools()
        made_up.pools["made_up"].stages.add(previous_sha256=sha[b"merged"]).results.add(
            directory="results_0", name="a.binpb", sha256=sha[b"a"]
        )
        recorded_plans.check_handed(made_up, "made_up", 0, merged, [results])
        with self.assertRaises(ValueError) as raised:
            recorded_plans.check_handed(made_up, "made_up", 0, None, [results])
        self.assertEqual(
            str(raised.exception),
            "stage 0 of made_up is handed the merged plan (none), where its "
            f"planner was handed {sha[b'merged']}",
        )
        (results / "a.binpb").write_bytes(b"b")
        with self.assertRaises(ValueError) as raised:
            recorded_plans.check_handed(made_up, "made_up", 0, merged, [results])
        self.assertEqual(
            str(raised.exception),
            f"stage 0 of made_up is handed the results [('results_0', 'a.binpb', "
            f"'{sha[b'b']}')], where its planner was handed [('results_0', "
            f"'a.binpb', '{sha[b'a']}')]",
        )

    def test_what_isnt_recorded_is_refused(self) -> None:
        plan, requests = self.root / "plan.binpb", self.root / "requests"
        requests.mkdir()
        with self.assertRaises(ValueError) as raised:
            recorded_plans.write(self.recorded, "other", 0, plan, requests)
        self.assertEqual(str(raised.exception), "no pool other is recorded")
        with self.assertRaises(ValueError) as raised:
            recorded_plans.write(self.recorded, "alone", 1, plan, requests)
        self.assertEqual(
            str(raised.exception), "the recording holds no stage 1 of alone"
        )
        del self.recorded.requests[:]
        with self.assertRaises(ValueError) as raised:
            recorded_plans.write(self.recorded, "alone", 0, plan, requests)
        (digest,) = self.recorded.pools["alone"].stages[0].requests
        self.assertEqual(
            str(raised.exception),
            f"stage 0 of alone names requests that aren't recorded: {digest}",
        )
        self.assertFalse(plan.exists())
        self.assertEqual(list(requests.iterdir()), [])


if __name__ == "__main__":
    unittest.main()
