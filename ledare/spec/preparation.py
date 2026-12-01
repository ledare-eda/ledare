# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A pool's stage merged by the merge tool that a pool's `LedareMerge`
actions run (`merge`, ledare/spec/merge), and a session that read back what
ngspice simulated of Ledare's estimate of each finger's stress held to it
(`check_read_back`) by the runner's crate's check
(ledare/spec/runner/readback.rs, `checked`), through its extension,
`ledare.spec._readback`: what the loop of a pool's stages in process
(stages.py) and a session simulated in process, a sweep's and a test's
(ledare/spec/measurements/framework/sessions.py), take of the pool's
Python, whose catalog, planning and reading the Rust programs replaced
(proposals/done/measurement_api.md, step 8)."""

from __future__ import annotations

import functools
import subprocess
import tempfile
from collections.abc import Callable, Collection, Iterable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.sim import readback, stress
from ledare.spec import _readback, preparation_pb2


@dataclass(frozen=True)
class Checked:
    """What a session's read-backs showed: how many BSIM4 instances they
    read, a sample's once, how many of them took a stress (sa and sb above
    0, nf 1), the scales that their delvto shows, and each problem, naming
    the instance and what ngspice had."""

    instances: int = 0
    fingers: int = 0
    scales: frozenset[float] = frozenset()
    problems: tuple[str, ...] = ()


def checked(
    outputs: Mapping[str, bytes],
    read_back: str,
    seeds: Sequence[int],
    negated: bool,
    scales: Collection[float],
    cells: Mapping[str, stress.Coefficients],
    *,
    mosfets: int | None = None,
    fingers: int | None = None,
) -> Checked:
    """The runner's crate's check of a session's result, its `outputs` by
    their names, which the source called `read_back` wrote: of each of
    `seeds`, and with `negated`, of a sample's circuit with every dealt
    value negated too, each instance held to the estimate at the scale of
    `scales`, those that its netlist carries, by `cells`' coefficients, and
    where given, ngspice's counts of its instances to `mosfets` and
    `fingers`. A readback.ReadbackError, in the crate's words, where the
    result has no read-back that reads or another source wrote it.

    It takes a session's limits, as the pools do, which differ from the
    Python check that the crate replaced (ledare/sim/readback.py, until
    step 8) only where no session reaches them:

    - a read-back is UTF-8 text, and its numbers are of ASCII digits, as
      ngspice's %.17g writes them: one of other bytes is refused, as one
      of other digits is no number, where the Python raised a
      UnicodeDecodeError, and read Unicode digits as Python's `float`
      does;
    - a finger of no width takes no shift, and passes where its delvto and
      mulu0 are 0 and 1, as the crate's division by its width gives an
      infinite ratio, where the Python raised a ZeroDivisionError;
    - `seeds`, `mosfets` and `fingers` are a session's uint32 fields: a
      negative one, or one beyond 4294967295, raises an OverflowError, as
      the extension converts it, where the Python named it in a problem or
      found no read-back of it."""
    try:
        instances, shifted, shown, problems = _readback.checked(
            dict(outputs),
            read_back,
            list(seeds),
            negated,
            list(scales),
            {
                cell: (c.kvth0, c.ku0, c.wkvth0, c.wku0, c.reference)
                for cell, c in cells.items()
            },
            mosfets,
            fingers,
        )
    except ValueError as error:
        raise readback.ReadbackError(str(error)) from None
    return Checked(instances, shifted, frozenset(shown), tuple(problems))


def raise_problems(found: Checked, session: str) -> None:
    """Raises a readback.ReadbackError of `found`'s problems, of `session`,
    in the runner's crate's words, if it has any."""
    error = _readback.problems(list(found.problems), session)
    if error is not None:
        raise readback.ReadbackError(error)


def seeds(names: Iterable[str]) -> list[int]:
    """The seeds whose analyses a result's outputs, by their `names`, hold,
    each `<seed>_<index>.raw`, each once, in increasing order: of ASCII
    digits, and within a session's uint32 seed, as the deck compiler names
    them. A name of a seed beyond it names none, as the pools take it (the
    runner's crate's `seeds`), where the Python check that the crate
    replaced gave it."""
    return _readback.seeds(list(names))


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
    none are given (`checked`); raises a `readback.ReadbackError` where
    ngspice simulated it otherwise or wrote no read-back that reads, naming
    the invocation `invocation`, the session and the instance, so that no
    measurement reads such a session, and a ValueError where no coefficients
    are given. A session that read nothing back passes. As the runner's
    crate holds a pool's sessions, of their own seeds, and a call simulated
    in process its session's every seed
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
        found = checked(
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
    raise_problems(found, label)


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
