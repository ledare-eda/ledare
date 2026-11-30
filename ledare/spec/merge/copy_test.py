# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That a planning round's tool (preparation_plan) writes, where every
invocation of the previous stage's plan is complete, the bytes that the
planner writes for it (`preparation.plan_stage`, whose plan the planners
write with Python's deterministic encoding), in the last round too, and an
empty directory of requests, without running the planner; and that it runs
the planner in its place, with its arguments and environment, in every
other round. The pool's plans are made as a pool makes them: each stage's
planned by `plan_stage` and merged by the merge tool, with results of
their sessions."""

from __future__ import annotations

import os
import stat
import subprocess
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity
from ledare.runfiles import own_path
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Netlist, ground
from ledare.sim import kernel, session_pb2
from ledare.sim.simulator import Op
from ledare.spec import measurement_pb2, preparation_pb2
from ledare.spec import preparation as prep
from ledare.spec.bench import (
    Bench,
    Done,
    MeasurementData,
    Simulation,
    Step,
    dimension,
    measurement,
    use,
)
from ledare.spec.conditions import Condition, nominal

_TOOL = own_path("ledare/spec/merge/preparation_plan")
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


def _tool() -> str:
    files = runfiles.Create()
    path = files.Rlocation(_TOOL) if files is not None else None
    if path is None:
        raise RuntimeError(f"cannot find the planning tool ({_TOOL}) in runfiles")
    return path


class _Source(Bench):
    """A source at `level`, whose requests at levels of one condition share
    a session."""

    def __init__(self, condition: Condition, level: float) -> None:
        self.condition = condition
        self.level = level

    def _request(self) -> Simulation:
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VALUE", parts.vsource(self.level), p="value", n=GROUND)
        return Simulation(
            netlist.build("test", [ground(GROUND)]), self.condition, (Op(),)
        )

    @measurement(prepare=_request, result=dimension("V"))
    def value(self, data: MeasurementData) -> Quantity:
        return Quantity(value=data.sessions[0][0].scalar_v("value"), unit="V")

    def _start(self) -> Step:
        return Step((self._request(),), measurement_pb2.NamedValue(value=0))

    def _advance(self, data: MeasurementData) -> Done:
        return Done(state=measurement_pb2.NamedValue(value=1))

    # Done in the second stage, so that the first stage's plan has an
    # invocation that isn't complete, and the second's none.
    @measurement(
        prepare=_start, advance=_advance, max_stages=_STAGES, result=dimension("V")
    )
    def adaptive(self, data: MeasurementData) -> Quantity:
        return Quantity(value=data.state_as(measurement_pb2.NamedValue).value, unit="V")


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
        self.addCleanup(patch.stopall)
        patch(
            "ledare.sim.simulator.pdk_lib.models_root", return_value=Path("/models")
        ).start()
        patch(
            "ledare.sim.simulator.pdk_lib.mismatch_root",
            return_value=Path("/mismatch_models"),
        ).start()
        self.planner = self.root / "planner"
        self.planner.write_text(_PLANNER)
        self.planner.chmod(self.planner.stat().st_mode | stat.S_IXUSR)
        condition = next(iter(nominal.resolve(pdk_lib.load("gf180mcuD"))))
        # Twelve, whose ids ("bench/10" before "bench/2") are in another
        # order than the catalog's; three whose requests share a session.
        benches = [_Source(condition, 0.25 * level) for level in range(12)]
        # And three Monte Carlo samples of one chunk at two levels, whose
        # requests share a session with the models that deal mismatch, seed
        # by seed, and its read-back, gf180mcuD's: the copy writes Python's
        # bytes of their seams and of such a session.
        sampled = [
            _Source(replace(condition, sample=sample, mismatch=True), level)
            for sample, level in ((1, 0.5), (2, 0.5), (1, 0.75))
        ]
        self.catalog = prep.Catalog.for_bench(
            *(use(bench, _Source.value.call()) for bench in benches[:9]),
            *(use(bench, _Source.adaptive.call()) for bench in benches[9:]),
            *(use(bench, _Source.value.call()) for bench in sampled),
        )
        # The merged plan of each stage, and the results that it names.
        self.merged: list[Path] = []
        self.results = prep.Results()
        previous = None
        for stage in range(_STAGES):
            plan = self._python(previous, stage)
            manifest = self.root / f"stage_{stage}_plan.binpb"
            manifest.write_bytes(plan.SerializeToString(deterministic=True))
            sessions = {
                False: self.root / f"requests_{stage}",
                True: self.root / f"mismatch_requests_{stage}",
            }
            previous = prep.merge(
                manifest,
                self.root / f"planned_{stage}",
                sessions[False],
                sessions[True],
            )
            self.merged.append(self.root / f"stage_{stage}.binpb")
            self.merged[-1].write_bytes(previous.SerializeToString(deterministic=True))
            results = {
                dealt: self.root / f"{'mismatch_' * dealt}results_{stage}"
                for dealt in (False, True)
            }
            for dealt, directory in results.items():
                _simulated(sessions[dealt], directory)
            self.results.directories += (results[False],)
            self.results.mismatch_directories += (results[True],)
            self.results.combine(previous.combined)

    def _python(
        self, previous: preparation_pb2.Preparation | None, stage: int
    ) -> preparation_pb2.Preparation:
        return prep.plan_stage(
            self.catalog,
            previous,
            self.results,
            self.root / f"planned_{stage}",
            _STAGES,
        )

    def _round(self, stage: int, final: bool) -> tuple[list[str], Path]:
        """The planner's arguments in round `stage`, as a pool gives them,
        and the directory of its requests."""
        requests = self.root / f"tool_planned_{stage}"
        return [
            "plan",
            "--input-paths",
            f"--simulation-plan-out={self.root / f'tool_plan_{stage}.binpb'}",
            f"--simulation-requests-out={requests}",
            f"--simulation-stages={_STAGES}",
            *([f"--simulation-previous={self.merged[stage - 1]}"] if stage else []),
            *(f"--simulation-results={path}" for path in self.results.directories),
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
        plan = self._python(
            preparation_pb2.Preparation.FromString(self.merged[-1].read_bytes()),
            _STAGES,
        )
        # What the last round's planner requires before it writes its plan.
        self.assertTrue(all(invocation.complete for invocation in plan.invocations))
        self.assertEqual(list((self.root / f"planned_{_STAGES}").iterdir()), [])
        expected = plan.SerializeToString(deterministic=True)
        self.assertNotEqual(
            [invocation.id for invocation in plan.invocations],
            [entry.id for entry in self.catalog.entries],
        )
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
