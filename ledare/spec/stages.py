# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A pool's stages run in process, without Bazel, as a pool's actions run
them (ledare/spec/simulation.bzl's `_pool`), under the same names in a
directory: each stage planned by the caller (`Planning`) into its plan,
`stage_<k>_plan.binpb`, and its requests, `stage_<k>_plan_requests`;
merged by the pool's merge tool into `stage_<k>.binpb`, `requests_<k>` and
`mismatch_requests_<k>`, as `LedareMerge` merges it; and, but the last,
whose plan completes every invocation, each of its sessions simulated with
the PDK's models, or with the copy that deals mismatch, into `results_<k>`
or `mismatch_results_<k>`, under its request's name, as `LedareSimulate`
simulates it. It is the one loop of a pool's stages in process: a sweep's
spec check runs it with the runner's steps (data_run.py), and a sweep's
sign-off pools, the fixtures' generators and the tests with sign-off's
planners (ledare/signoff/local_pool.py).

Its sessions are simulated through the run's session cache
(`session_cache.execute`), so that a sweep's variants share their results,
in an order of this process's (`session_cache.spread`), as many at once as
LEDARE_WORKERS allows (`map_conditions`), each at most `timeout` seconds.
Where a session of several requests fails, the failure names every
invocation of each of them, once, as it fails each of them; a session that
runs past its deadline is that timeout as the solver raised it
(`kernel.SimulationTimeout`), its words and all. Where several sessions of
a stage fail, the one reported is the first to fail in this process's
order, which needn't be the one that a build reports first.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping
from dataclasses import dataclass
from pathlib import Path

from ledare.parallel import map_conditions
from ledare.pdk import pdk as pdk_lib
from ledare.sim import kernel, session_cache, session_pb2
from ledare.spec import preparation, preparation_pb2


@dataclass(frozen=True)
class Stage:
    """A stage that its planning plans: its number, from 0; whether it is
    the last, whose plan must complete every invocation; the merged plan of
    the stage before, None of the first; the results of the stages so far,
    with the PDK's models and with the copy that deals mismatch; and where
    the planning writes its plan, and its requests, a directory that
    exists."""

    number: int
    last: bool
    previous: Path | None
    results: tuple[Path, ...]
    mismatch_results: tuple[Path, ...]
    plan: Path
    requests: Path


@dataclass(frozen=True)
class Pool:
    """A pool's stages run: its last merged plan, which its readers read,
    and its results."""

    manifest: Path
    results: tuple[Path, ...]
    mismatch_results: tuple[Path, ...]


# What plans a stage, writing its plan and its requests.
Planning = Callable[[Stage], None]


def run(
    directory: Path,
    stages: int,
    planning: Planning,
    pdk: pdk_lib.Pdk,
    *,
    timeout: int = 3600,
) -> Pool:
    """The pool of `stages` simulated stages that `planning` plans, the last
    stage after them planned too, run in `directory`, which exists, on
    `pdk`'s models: each stage merged, and the sessions of each but the
    last simulated, each at most `timeout` seconds. Raises what planning
    raises, a ValueError where a stage doesn't merge, and
    kernel.SimulationError where a session fails, a SimulationTimeout as it
    is."""
    if type(timeout) is not int or timeout < 1:
        raise ValueError("simulation timeout must be a positive integer")
    if stages < 1:
        raise ValueError("invalid stage capacity")
    roots = {False: pdk_lib.models_root(pdk), True: pdk_lib.mismatch_root(pdk)}
    ngspice, environment = kernel.ngspice()
    results: dict[bool, list[Path]] = {False: [], True: []}
    previous: Path | None = None
    for number in range(stages + 1):
        stage = Stage(
            number=number,
            last=number == stages,
            previous=previous,
            results=tuple(results[False]),
            mismatch_results=tuple(results[True]),
            plan=directory / f"stage_{number}_plan.binpb",
            requests=directory / f"stage_{number}_plan_requests",
        )
        stage.requests.mkdir()
        planning(stage)
        merged = directory / f"stage_{number}.binpb"
        sessions = {
            False: directory / f"requests_{number}",
            True: directory / f"mismatch_requests_{number}",
        }
        preparation.merge(
            stage.plan, stage.requests, sessions[False], sessions[True], merged=merged
        )
        previous = merged
        if stage.last:
            break
        out = {
            False: directory / f"results_{number}",
            True: directory / f"mismatch_results_{number}",
        }
        _simulated(
            stage.plan, merged, sessions, out, roots, ngspice, environment, timeout
        )
        for dealt, path in out.items():
            results[dealt].append(path)
    assert previous is not None
    return Pool(previous, tuple(results[False]), tuple(results[True]))


def _simulated(
    planned: Path,
    merged: Path,
    sessions: Mapping[bool, Path],
    out: Mapping[bool, Path],
    roots: Mapping[bool, Path],
    ngspice: str,
    environment: Mapping[str, str],
    timeout: int,
) -> None:
    """Each session of a merged stage, `sessions` by whether it simulates
    with the models that deal mismatch, simulated with the models in `roots`,
    its files in `out`, in a directory named by its request's digest, as the
    solver's actions write them. A session of several
    requests, which the merged plan's `combined` names but the stage's plan
    `planned` doesn't, as it carries the earlier stages', fails naming each
    invocation of each of them once, each request by its digest and its
    models, as a request's digest doesn't say which it simulates with; but
    one that times out raises the timeout as it is."""
    plan = preparation_pb2.Preparation.FromString(planned.read_bytes())
    earlier = {(found.digest, found.mismatch_models) for found in plan.combined}
    shared = {
        (found.digest, found.mismatch_models): tuple(found.members)
        for found in preparation_pb2.Preparation.FromString(
            merged.read_bytes()
        ).combined
        if (found.digest, found.mismatch_models) not in earlier
    }
    invoked: dict[tuple[str, bool], set[str]] = {}
    for invocation in plan.invocations:
        for session in invocation.sessions:
            key = (session.digest, session.mismatch_models)
            invoked.setdefault(key, set()).add(invocation.id)
    work = [
        (path.name, dealt)
        for dealt in (False, True)
        for path in sorted(sessions[dealt].iterdir())
    ]
    for path in out.values():
        path.mkdir()

    def simulate(item: tuple[str, bool]) -> None:
        name, dealt = item
        request = session_pb2.SessionRequest.FromString(
            (sessions[dealt] / name).read_bytes()
        )
        directory = out[dealt] / name.removesuffix(".binpb")
        directory.mkdir()
        try:
            session_cache.execute(
                request,
                roots[dealt],
                ngspice,
                environment,
                timeout=timeout,
                directory=directory,
            )
        except kernel.SimulationTimeout:
            raise
        except kernel.SimulationError as error:
            members = shared.get((name.removesuffix(".binpb"), dealt))
            if members is None:
                raise
            ids = sorted(
                {id for member in members for id in invoked.get((member, dealt), ())}
            )
            raise kernel.SimulationError(
                f"a session of {len(members)} requests failed, which fails "
                f"each of them: {', '.join(ids)}; {error}"
            ) from error

    map_conditions(simulate, session_cache.spread(work))
