# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That a planning round's tool (preparation_plan) writes, where every
invocation of the previous stage's plan is complete, the bytes that the
planner writes for it, in the last round too, and an empty directory of
requests, without running the planner; and that it runs the planner in its
place, with its arguments and environment, in every other round. The
pool's plans are made as a pool makes them: each stage's as its planner
wrote it, then merged by the merge tool, with results of their sessions.
The planner is the Python catalog's (preparation.py's `plan_stage`), whose
plans the planners write with Python's deterministic encoding, of the
declaration that the recording names, its stages recorded before step 8 of
proposals/done/measurement_api.md deleted it (testdata/copy.txtpb,
ledare/spec/recorded_plans.py)."""

from __future__ import annotations

import hashlib
import os
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.runfiles import own_path
from ledare.sim import kernel, session_pb2
from ledare.spec import preparation_pb2, recorded_plans

_TOOL = own_path("ledare/spec/merge/preparation_plan")
_MERGE = own_path("ledare/spec/merge/preparation_merge")
_STAGES = 2

# A planner that writes its arguments, a line each, into the file that
# $PLANNED names.
_PLANNER = """#!/bin/sh
for argument in "$@"; do printf '%s\\n' "$argument"; done > "$PLANNED"
"""

# An operating point's plot, as the kernel writes it.
_RAW = (
    b"Title: test\nPlotname: Operating Point\nFlags: real\n"
    b"No. Variables: 1\nNo. Points: 1\nVariables:\n\t0\tv(value)\tvoltage\n"
    b"Binary:\n\x00\x00\x00\x00\x00\x00\xf0?"
)


def _tool(location: str = _TOOL) -> str:
    files = runfiles.Create()
    path = files.Rlocation(location) if files is not None else None
    if path is None:
        raise RuntimeError(f"cannot find {location} in runfiles")
    return path


# The recording's pool: the stages that the catalog planned of the
# declaration of a source at each of twelve levels (0.25 a step) of
# gf180mcuD's nominal condition, the first nine measured once
# ("bench/0" to "bench/8") and the last three in two stages, done in the
# second ("bench/9" to "bench/11"); and of three Monte Carlo samples of one
# chunk at two levels, sample 1 and 2 at 0.5 and sample 1 at 0.75
# ("bench/12" to "bench/14"), whose requests share a session with the
# models that deal mismatch, seed by seed, and its read-back, gf180mcuD's:
# the copy writes Python's bytes of their seams and of such a session.
_RECORDED = own_path("ledare/spec/merge/testdata/copy.txtpb")
_POOL = "sources"
_INVOCATIONS = 15


def _simulated(sessions: Path, results: Path) -> None:
    """A result of every session in `sessions`, in `results`, as a pool's
    solver actions write them."""
    results.mkdir()
    for path in sessions.iterdir():
        request = session_pb2.SessionRequest.FromString(path.read_bytes())
        result = session_pb2.SessionResult(request_digest=kernel.digest(request))
        for output in request.outputs:
            # A read-back of ngspice's instances lists none: the circuit has
            # no MOSFET.
            result.waveforms.add(
                name=output.name,
                raw=b"" if output.text else _RAW,
            )
        (results / path.name).write_bytes(result.SerializeToString(deterministic=True))


class CopyTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.planner = self.root / "planner"
        self.planner.write_text(_PLANNER)
        self.planner.chmod(self.planner.stat().st_mode | stat.S_IXUSR)
        self.recorded = recorded_plans.load(_RECORDED)
        # The merged plan of each stage, and the results that it names: those
        # of the PDK's models, which the planner is given, and of the copy
        # that deals mismatch, which it was handed too.
        self.merged: list[Path] = []
        self.results: list[Path] = []
        self.mismatch_results: list[Path] = []
        for stage in range(_STAGES):
            self._handed(stage)
            manifest = self.root / f"stage_{stage}_plan.binpb"
            planned = self.root / f"planned_{stage}"
            planned.mkdir()
            recorded_plans.write(self.recorded, _POOL, stage, manifest, planned)
            sessions = {
                False: self.root / f"requests_{stage}",
                True: self.root / f"mismatch_requests_{stage}",
            }
            merged_path = self.root / f"stage_{stage}.binpb"
            completed = subprocess.run(
                [
                    _tool(_MERGE),
                    f"--manifest={manifest}",
                    f"--requests={planned}",
                    f"--output={merged_path}",
                    f"--requests-output={sessions[False]}",
                    f"--mismatch-requests-output={sessions[True]}",
                ],
                capture_output=True,
                check=False,
            )
            self.assertEqual(completed.returncode, 0, completed.stderr.decode())
            self.merged.append(merged_path)
            results = {
                dealt: self.root / f"{'mismatch_' * dealt}results_{stage}"
                for dealt in (False, True)
            }
            for dealt, directory in results.items():
                _simulated(sessions[dealt], directory)
            self.results.append(results[False])
            self.mismatch_results.append(results[True])

    def _handed(self, stage: int) -> None:
        """Refuses stage `stage` handed other than the catalog's planner was:
        the merged plan of the stage before, and the results so far."""
        recorded_plans.check_handed(
            self.recorded,
            _POOL,
            stage,
            self.merged[stage - 1] if stage else None,
            [*self.results, *self.mismatch_results],
        )

    def _round(self, stage: int, final: bool) -> tuple[list[str], Path]:
        """The planner's arguments in round `stage`, as a pool gives them,
        and the directory of its requests."""
        requests = self.root / f"tool_planned_{stage}"
        return [
            "plan",
            f"--simulation-plan-out={self.root / f'tool_plan_{stage}.binpb'}",
            f"--simulation-requests-out={requests}",
            f"--simulation-stages={_STAGES}",
            *([f"--simulation-previous={self.merged[stage - 1]}"] if stage else []),
            *(f"--simulation-results={path}" for path in self.results),
            *(["--simulation-final"] if final else []),
        ], requests

    def _run(self, arguments: list[str]) -> subprocess.CompletedProcess[bytes]:
        return subprocess.run(
            [_tool(), str(self.planner), *arguments],
            env={**os.environ, "PLANNED": str(self.root / "planned")},
            capture_output=True,
            check=False,
        )

    def test_a_round_whose_work_is_done_writes_the_planners_bytes(self) -> None:
        # Planned of the merged plan of the stage before and the results, as
        # the copy is given them.
        self._handed(_STAGES)
        last = self.recorded.pools[_POOL].stages[_STAGES]
        # The bytes that the planner wrote, held to their recorded SHA-256.
        expected = recorded_plans.plan_bytes(self.recorded, _POOL, _STAGES)
        plan = preparation_pb2.Preparation.FromString(expected)
        # What the last round's planner requires before it writes its plan,
        # and the requests that it wrote: none.
        self.assertTrue(all(invocation.complete for invocation in plan.invocations))
        self.assertEqual(list(last.requests), [])
        # By their ids, "bench/10" before "bench/2", another order than the
        # declaration's.
        ids = [invocation.id for invocation in plan.invocations]
        self.assertEqual(ids, sorted(f"bench/{k}" for k in range(_INVOCATIONS)))
        self.assertNotEqual(ids, [f"bench/{k}" for k in range(_INVOCATIONS)])
        self.assertTrue(plan.combined)
        self.assertTrue(
            any(s.mismatch_models and s.shared_outputs for s in plan.combined)
        )
        self.assertTrue(
            any(s.seams for invocation in plan.invocations for s in invocation.sessions)
        )
        for final in (True, False):
            with self.subTest(final=final):
                arguments, requests = self._round(_STAGES, final)
                completed = self._run(arguments)
                self.assertEqual(completed.returncode, 0, completed.stderr.decode())
                written = self.root / f"tool_plan_{_STAGES}.binpb"
                self.assertEqual(written.read_bytes(), expected)
                self.assertEqual(list(requests.iterdir()), [])
                self.assertFalse((self.root / "planned").exists())
                written.unlink()
                requests.rmdir()

    def test_a_last_plan_that_isnt_its_planners_is_refused(self) -> None:
        """The last round's plan, recorded with a SHA-256 that its bytes
        don't have, as of a plan edited by hand, is refused, naming the pool
        and the stage, before any round compares it."""
        last = self.recorded.pools[_POOL].stages[_STAGES]
        sha = hashlib.sha256(last.plan.SerializeToString(deterministic=True))
        written = last.plan_sha256
        self.assertEqual(sha.hexdigest(), written)
        last.plan_sha256 = "0" * 64
        with self.assertRaises(ValueError) as raised:
            recorded_plans.plan_bytes(self.recorded, _POOL, _STAGES)
        self.assertEqual(
            str(raised.exception),
            f"stage {_STAGES} of {_POOL}'s plan is {written}, where its planner "
            f"wrote {'0' * 64}",
        )

    def test_other_rounds_run_the_planner_with_their_arguments(self) -> None:
        # The first round, and one whose previous plan has an invocation
        # that isn't complete.
        previous = preparation_pb2.Preparation.FromString(self.merged[0].read_bytes())
        self.assertFalse(
            all(invocation.complete for invocation in previous.invocations)
        )
        for stage in (0, 1):
            with self.subTest(stage=stage):
                arguments, requests = self._round(stage, final=False)
                completed = self._run(arguments)
                self.assertEqual(completed.returncode, 0, completed.stderr.decode())
                planned = self.root / "planned"
                self.assertEqual(planned.read_text().splitlines(), arguments)
                self.assertFalse(requests.exists())
                planned.unlink()

    def test_a_planner_that_cant_run_fails_the_round(self) -> None:
        arguments, _ = self._round(0, final=False)
        completed = subprocess.run(
            [_tool(), str(self.root / "missing"), *arguments],
            capture_output=True,
            check=False,
        )
        self.assertEqual(completed.returncode, 1)
        self.assertIn("can't run the planner", completed.stderr.decode())


if __name__ == "__main__":
    unittest.main()
