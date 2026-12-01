# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A pool's stage merged by the merge tool that a pool's `LedareMerge`
actions run (`merge`, ledare/spec/merge), and a session that read back what
ngspice simulated of Ledare's estimate of each finger's stress held to it
(`check_read_back`): what the loop of a pool's stages in process
(stages.py) and a session simulated in process, a sweep's and a test's
(ledare/spec/measurements/framework/sessions.py), take of the pool's
Python, whose catalog, planning and reading the Rust programs replaced
(proposals/measurement_api.md, step 8)."""

from __future__ import annotations

import functools
import subprocess
import tempfile
from collections.abc import Callable, Iterable, Mapping, Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.sim import readback, stress
from ledare.spec import preparation_pb2


def check_read_back(
    session: preparation_pb2.PreparedSession,
    stressed: Iterable[preparation_pb2.StressedSession],
    raw: Mapping[str, bytes],
    cells: Callable[[], Mapping[str, stress.Coefficients]] | None,
    invocation: str,
    seeds: Sequence[int] | None = None,
) -> None:
    """Of `session`, whose result's outputs are `raw`, by their names, where
    its deck read back what ngspice simulated of Ledare's estimate of each
    finger's stress (`PreparedSession.read_back`): each instance held to the
    estimate, by the coefficients that `cells` gives, at the scales that
    `stressed`, its invocation's, carries of it, and ngspice's counts of its
    instances to those that its netlist wrote (`PreparedSession.mosfets` and
    `fingers`), of each of `seeds`, or of the session's own seed alone where
    none are given; raises a `readback.ReadbackError` where ngspice simulated
    it otherwise or wrote no read-back that reads, naming the invocation
    `invocation`, the session and the instance, so that no measurement reads
    such a session, and a ValueError where no coefficients are given. A
    session that read nothing back passes. As the runner's crate holds a
    pool's sessions, of their own seeds (ledare/spec/runner/readback.rs), and
    a call simulated in process its session's every seed
    (ledare/spec/measurements/framework/sessions.py)."""
    if not session.read_back:
        return
    if cells is None:
        raise ValueError(
            f"{session.digest} read back what ngspice simulated, which "
            "no coefficients were given to check"
        )
    scales = {
        scale
        for found in stressed
        if (found.digest, found.mismatch_models)
        == (session.digest, session.mismatch_models)
        for module in found.modules
        for scale in module.scales
    }
    label = f"{invocation}: session {session.digest}"
    try:
        found = readback.checked(
            raw,
            session.read_back,
            [session.seed] if seeds is None else list(seeds),
            session.mismatch_models,
            scales,
            cells(),
            mosfets=session.mosfets,
            fingers=session.fingers,
        )
    except readback.ReadbackError as error:
        # A read-back that doesn't read, or none, named as a problem is.
        raise type(error)(f"{label}: {error}") from error
    readback.raise_problems(found, label)


_MERGE = ledare_runfiles.own_path("ledare/spec/merge/preparation_merge")


@functools.cache
def _merge_tool() -> str:
    files = runfiles.Create()
    path = files.Rlocation(_MERGE) if files is not None else None
    if path is None:
        raise RuntimeError(f"cannot find the merge tool ({_MERGE}) in runfiles")
    return path


def merge(
    manifest: Path,
    directory: Path,
    output: Path,
    mismatch_output: Path | None = None,
    *,
    merged: Path | None = None,
) -> preparation_pb2.Preparation:
    """A stage's plan, in `manifest`, merged, and the solver sessions of its
    requests, in `directory`, in `output`: a request alone, or a session
    for several that share their lines, which the plan's `combined` records
    with those of the earlier stages; but those of sessions that simulate
    with the models that deal mismatch (`PreparedSession.mismatch_models`)
    in `mismatch_output`, whose solvers take that copy of the models,
    merged alike apart from the others; a request that sessions simulate
    with both is in both. The merge tool (ledare/spec/merge), which a
    pool's `LedareMerge` actions run, merges them, writing the merged plan
    in `merged`, as a pool's merged plan is the tool's bytes, or in a
    temporary file; a ValueError says why it can't."""
    with tempfile.TemporaryDirectory(prefix="ledare-merge-") as temporary:
        plan = merged if merged is not None else Path(temporary) / "plan.binpb"
        completed = subprocess.run(
            [
                _merge_tool(),
                f"--manifest={manifest}",
                f"--requests={directory}",
                f"--output={plan}",
                f"--requests-output={output}",
                *(
                    [f"--mismatch-requests-output={mismatch_output}"]
                    if mismatch_output is not None
                    else []
                ),
            ],
            capture_output=True,
            check=False,
        )
        if completed.returncode != 0:
            # The status too, as a tool that a signal stops says nothing.
            raise ValueError(
                f"the merge tool exited with {completed.returncode}: "
                + completed.stderr.decode(errors="replace").strip()
            )
        return preparation_pb2.Preparation.FromString(plan.read_bytes())
