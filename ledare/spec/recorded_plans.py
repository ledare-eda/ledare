# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Pools' stages as a planner planned them, recorded (recorded_plans.proto,
ledare/signoff/record_python.py), which a test writes again where a planner
writes a stage, each plan and each request the bytes that the planner
wrote: the stages that the Python catalog planned (preparation.py's
`plan_stage`) of the declarations of the tests that replay them, before
step 8 of proposals/done/measurement_api.md deleted it. Each stage's plan is
held to the SHA-256 that its planner's bytes had, and what a stage is
handed, the merged plan of the stage before and the results so far, to
what the planner was handed, so that a recording edited by hand, or a loop
that hands a stage other files, is refused, naming the pool and the
stage."""

from __future__ import annotations

import hashlib
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.sim import kernel
from ledare.spec import recorded_plans_pb2, stages


def load(location: str) -> recorded_plans_pb2.RecordedPools:
    """The recording at `location` in the runfiles."""
    files = runfiles.Create()
    found = files.Rlocation(location) if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"{location} is not in the runfiles")
    return text_format.Parse(
        Path(found).read_text(), recorded_plans_pb2.RecordedPools()
    )


def _stage(
    recorded: recorded_plans_pb2.RecordedPools, pool: str, number: int
) -> recorded_plans_pb2.RecordedStage:
    if pool not in recorded.pools:
        raise ValueError(f"no pool {pool} is recorded")
    stages_of = recorded.pools[pool].stages
    if number >= len(stages_of):
        raise ValueError(f"the recording holds no stage {number} of {pool}")
    return stages_of[number]


def handed(
    previous: Path | None, results: Sequence[Path]
) -> tuple[str, list[tuple[str, str, str]]]:
    """What a stage is handed, as a recording holds it: the SHA-256 of the
    merged plan of the stage before, empty for the first, and each file of
    each session's directory of `results`, the results' directories so far,
    by the results' directory's name and its path in it,
    `<digest>/<file>`, with its SHA-256, sorted."""
    files = sorted(
        (
            directory.name,
            str(path.relative_to(directory)),
            hashlib.sha256(path.read_bytes()).hexdigest(),
        )
        for directory in results
        for path in directory.rglob("*")
        if path.is_file()
    )
    sha = hashlib.sha256(previous.read_bytes()).hexdigest() if previous else ""
    return sha, files


def check_handed(
    recorded: recorded_plans_pb2.RecordedPools,
    pool: str,
    number: int,
    previous: Path | None,
    results: Sequence[Path],
) -> None:
    """Refuses stage `number` of `recorded`'s pool `pool` handed other than
    its planner was: the merged plan of the stage before, `previous`, and
    the files of `results`."""
    stage = _stage(recorded, pool, number)
    sha, files = handed(previous, results)
    if sha != stage.previous_sha256:
        raise ValueError(
            f"stage {number} of {pool} is handed the merged plan "
            f"{sha or '(none)'}, where its planner was handed "
            f"{stage.previous_sha256 or '(none)'}"
        )
    expected = sorted((f.directory, f.name, f.sha256) for f in stage.results)
    if files != expected:
        raise ValueError(
            f"stage {number} of {pool} is handed the results {files}, where its "
            f"planner was handed {expected}"
        )


def plan_bytes(
    recorded: recorded_plans_pb2.RecordedPools, pool: str, number: int
) -> bytes:
    """Stage `number` of `recorded`'s pool `pool`'s plan, the bytes that its
    planner wrote; refuses a pool or a stage that the recording lacks, and a
    plan whose bytes aren't those whose SHA-256 it records."""
    stage = _stage(recorded, pool, number)
    data = stage.plan.SerializeToString(deterministic=True)
    sha = hashlib.sha256(data).hexdigest()
    if sha != stage.plan_sha256:
        raise ValueError(
            f"stage {number} of {pool}'s plan is {sha}, where its planner wrote "
            f"{stage.plan_sha256}"
        )
    return data


def write(
    recorded: recorded_plans_pb2.RecordedPools,
    pool: str,
    number: int,
    plan: Path,
    requests: Path,
) -> None:
    """Stage `number` of `recorded`'s pool `pool`, its plan in `plan` and
    each of its requests in `requests`, a directory that exists, under its
    digest, as its planner wrote them; refuses a pool or a stage that the
    recording lacks, a plan whose bytes aren't those whose SHA-256 it
    records, and a request that it doesn't hold."""
    data = plan_bytes(recorded, pool, number)
    stage = _stage(recorded, pool, number)
    by_digest = {kernel.digest(request): request for request in recorded.requests}
    missing = [digest for digest in stage.requests if digest not in by_digest]
    if missing:
        raise ValueError(
            f"stage {number} of {pool} names requests that aren't recorded: "
            + ", ".join(missing)
        )
    plan.write_bytes(data)
    for digest in stage.requests:
        (requests / f"{digest}.binpb").write_bytes(
            by_digest[digest].SerializeToString(deterministic=True)
        )


def planning(
    recorded: recorded_plans_pb2.RecordedPools, pool: str, *, hand_off: bool = True
) -> stages.Planning:
    """`recorded`'s pool `pool` planned again, each stage as it was, each
    held to what its planner was handed where `hand_off`: not where the
    results are a simulation's, whose last digits are its CPU's."""

    def planned(stage: stages.Stage) -> None:
        if hand_off:
            check_handed(
                recorded,
                pool,
                stage.number,
                stage.previous,
                (*stage.results, *stage.mismatch_results),
            )
        write(recorded, pool, stage.number, stage.plan, stage.requests)

    return planned
