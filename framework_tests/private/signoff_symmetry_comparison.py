# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Step 7d's temporary comparison, which 7h removes
(proposals/measurement_api.md, step 7): the symmetry calibration's planner
and readings' writer in Rust (//ledare/signoff/symmetry:plan_rust and
:read_rust) held, on every block's live symmetry pool, to what the Python
pool and readings action wrote in the same build:

    bazel run //framework_tests/private:signoff_symmetry_comparison -- \\
        [--workers=<n>] [--only=<pool's stem>...] [-- <bazel build options>...]

It derives the pools, their stages and their readings apart from what it
compares, by `bazel query`: the live `symmetry_simulations` pools by rule
kind, but the negative fixtures that `fails_to_build_test` holds; the
`_symmetry_readings` targets by rule kind; and the comparison's inputs
(`name_<pdk>_symmetry_step7d_comparison_inputs`, ledare/ledare.bzl), one of
each for each pool, failing on any missing or extra.

It holds its build as step 7c's comparison holds its own, by the checks of
signoff_em_gate.py: it refuses Bazel's options that build nothing or that
would replace what it builds or logs (`refused_options`), and a target; it
builds every pool, the readings and the inputs of those that it compares,
and the programs in one invocation, whose execution log and events are written in a directory of
its own, bound to it by its options and by a nonce of its metadata
(`unbound`), every target that it asked for completed successfully
(`unbuilt`), no `LedareSimulate` in its log, a cached one counted too
(`simulated`), and each pool's plans, its planner's and the merged ones,
and its directories exactly its schedule's (`unstaged`). Every file that
it reads is one that the build's events list of a target that it asked
for, at the path that they give (`outputs_of`), each there, but a
directory of results of no file (`unmaterialized`, `absent`): of each
pool's inputs, its merged stages and their requests those of the pool's
own events, and its readings those of its readings target.

Then, of each pool, it runs the Rust chain as the pool's rule will: each
stage `0..=3` planned through the planning tool (preparation_plan), which
copies a stage whose previous plan is complete, the last with
`--simulation-final`, then merged (preparation_merge), reading the Python
pool's results, whose requests are the same; and the readings written of
the last stage. It compares strictly: each stage's planner's plan and its
merged plan, their wire bytes, of their top-level `Preparation.identity`
alone apart (`plan_difference`); each stage's planner's directory of
requests and its two merged ones, both there, their names and every
request byte for byte (`directory_difference`); and the readings byte for
byte. A program that
fails is a failure, never a comparison.

Before it compares, it runs the gate's own negative checks on modified
copies of a pool's planner's files, of the first of every pool that
requests anything, whether or not `--only` selects it (`_sample`,
`self_checks`), and its own (`_self_checks`). It exits 1 on any difference or failure."""

from __future__ import annotations

import argparse
import concurrent.futures
import os
import secrets
import shutil
import subprocess
import sys
import tempfile
import time
from collections.abc import Iterable, Sequence
from dataclasses import dataclass, field
from pathlib import Path

from framework_tests.private import signoff_em_gate as gate
from framework_tests.private.signoff_em_gate import Refused, label

SCOPE = "//blocks/... + //ledare/... + //framework_tests/..."
STAGES = 3
POOL = "_symmetry_simulations"
READINGS = "_symmetry_readings"
INPUTS = "_symmetry_step7d_comparison_inputs"
# The metadata's key by which the build's events are bound to the
# comparison's nonce (`gate.unbound`).
KEY = "SIGNOFF_SYMMETRY_COMPARISON"
# The programs' options whose values are files' paths.
PATHS = {
    "--descriptor",
    "--extracted",
    "--circuit",
    "--parameters-file",
    "--spec-file",
    "--requirements-file",
    "--estimate",
    "--stress-coefficients",
}
# The Python pool's merged plans and their directories of requests, which
# its inputs list, by their names: of each stage, `0..=STAGES`.
MERGED = frozenset(
    name
    for stage in range(STAGES + 1)
    for name in (
        f"stage_{stage}.binpb",
        f"requests_{stage}",
        f"mismatch_requests_{stage}",
    )
)
# The kinds of the inputs' other lines, each a file of the Python pool.
KINDS = ("python", "results", "mismatch_results", "readings")
PROGRAMS = {
    "plan": "//ledare/signoff/symmetry:plan_rust",
    "read": "//ledare/signoff/symmetry:read_rust",
    "copy": "//ledare/spec/merge:preparation_plan",
    "merge": "//ledare/spec/merge:preparation_merge",
}


def _bazel(workspace: Path, *args: str) -> str:
    """Runs Bazel in `workspace`, its output as text; fails where it does."""
    found = subprocess.run(
        [os.environ.get("BAZEL", "bazel"), *args],
        cwd=workspace,
        check=True,
        stdout=subprocess.PIPE,
        text=True,
    )
    return found.stdout


def _query(workspace: Path, expression: str) -> list[str]:
    """The labels of `expression`, sorted."""
    return sorted(
        line.strip()
        for line in _bazel(
            workspace, "query", "--output=label", expression
        ).splitlines()
        if line.strip()
    )


def _stem(given: str, suffix: str) -> str:
    """`given`, a target named `<stem><suffix>`, by its package and stem."""
    if not given.endswith(suffix):
        raise ValueError(f"{given} isn't named <stem>{suffix}")
    return given[: -len(suffix)]


def _refused(options: Sequence[str]) -> list[str]:
    """Why each of `options`, Bazel's build options after `--`, is refused:
    as step 7c's comparison refuses its own (`gate.refused_options`), and a
    target, which the comparison names itself."""
    return gate.refused_options(options) + [
        f"{option}: a target; the comparison names its own"
        for option in options
        if not option.startswith("-")
    ]


def _selected(stems: Iterable[str], only: Sequence[str]) -> set[str]:
    """The stems of `stems` that `only` names, each of which must name one;
    all of them where it names none."""
    known = set(stems)
    if not only:
        return known
    unknown = sorted(set(only) - known)
    if unknown:
        raise Refused(f"--only names no pool: {', '.join(unknown)}")
    return set(only)


@dataclass
class Pool:
    """A pool's comparison inputs: the programs' arguments and the Python
    pool's files, by their kinds, each a path in the execution root."""

    label: str
    arguments: list[str]
    python: dict[str, Path]
    results: list[Path]
    mismatch_results: list[Path]
    readings: Path


def _pool(
    target: str,
    listed: str,
    inputs: gate.Completed,
    staged: gate.Completed,
    outputs: dict[str, str],
    readings: Sequence[str],
    root: Path,
) -> Pool:
    """The pool `target`'s inputs, of the lines `listed` of its inputs'
    file, each path one of its inputs' target's default outputs, a file or
    a directory (`inputs`): its merged stages and their directories of
    requests those that the build's events give of the pool, of its plans
    and directories by their names (`outputs`), which the comparison reads
    of each stage, its planner's too; each of its results one of the pool's
    directories (`staged`); and its readings the readings target's
    (`readings`); refused where they aren't."""
    arguments: list[str] = []
    files: dict[str, list[str]] = {kind: [] for kind in KINDS}
    given = set(inputs.groups.get("default", [])) | set(inputs.directories)
    for line in listed.splitlines():
        flag, _, value = line.partition("=")
        if line.startswith("--") and flag not in PATHS:
            arguments.append(line)
            continue
        if flag not in PATHS and flag not in files:
            raise Refused(f"{target}: {line!r} is of no kind")
        if value not in given:
            raise Refused(f"{target}: {value} isn't of its inputs' outputs")
        if flag in PATHS:
            arguments.append(f"{flag}={root / value}")
        else:
            files[flag].append(value)
    merged = sorted(outputs[name] for name in MERGED if name in outputs)
    if sorted(files["python"]) != merged:
        raise Refused(
            f"{target}: its inputs list {sorted(files['python'])}, the build's "
            f"events {merged}"
        )
    unlisted = sorted(
        set(files["results"] + files["mismatch_results"]) - set(staged.directories)
    )
    if unlisted:
        raise Refused(f"{target}: results {unlisted} aren't the pool's")
    if files["readings"] != list(readings) or len(readings) != 1:
        raise Refused(
            f"{target}: its inputs read {files['readings']}, the build {readings}"
        )
    return Pool(
        target,
        arguments,
        {name: root / path for name, path in outputs.items()},
        [root / path for path in files["results"]],
        [root / path for path in files["mismatch_results"]],
        root / readings[0],
    )


@dataclass
class Compared:
    """What a pool's comparison attempted, compared alike, and what differed
    or failed."""

    label: str
    plans: int = 0
    stages: int = 0
    requests: int = 0
    mismatch_requests: list[str] = field(default_factory=list)
    readings: int = 0
    differences: list[str] = field(default_factory=list)
    seconds: float = 0.0

    @property
    def matched(self) -> bool:
        """Whether every stage's planner's plan and merged plan and the
        readings were compared alike, and nothing differed or failed."""
        return (
            not self.differences
            and self.plans == self.stages == STAGES + 1
            and self.readings == 1
        )


def _run(command: Sequence[str | Path], what: str) -> str | None:
    """Runs `command`; why it failed, or None."""
    found = subprocess.run(
        [str(part) for part in command],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    if found.returncode != 0:
        return f"{what} failed ({found.returncode}): {found.stderr.strip()}"
    return None


def _directories(rust: Path, python: Path, what: str) -> tuple[int, list[str]]:
    """How many requests the directories `rust`, which the Rust chain
    writes, and `python` hold alike, and how they differ: either not there,
    or a request missing, extra or of other bytes
    (`gate.directory_difference`)."""
    differs, same = gate.directory_difference(rust, python)
    return same, [] if differs is None else [f"{what}: {differs}"]


def _compare(pool: Pool, programs: dict[str, Path], scratch: Path) -> Compared:
    """The Rust chain of `pool`, run in `scratch`, compared with its
    Python's."""
    found = Compared(pool.label)
    start = time.monotonic()
    here = scratch / pool.label.strip("/").replace("/", "_").replace(":", "_")
    here.mkdir(parents=True)
    for stage in range(STAGES + 1):
        plan = here / f"stage_{stage}_plan.binpb"
        requests = here / f"stage_{stage}_plan_requests"
        arguments = [
            *pool.arguments,
            f"--simulation-plan-out={plan}",
            f"--simulation-requests-out={requests}",
            f"--simulation-stages={STAGES}",
        ]
        if stage > 0:
            arguments.append(
                f"--simulation-previous={here / f'stage_{stage - 1}.binpb'}"
            )
        arguments += [f"--simulation-results={path}" for path in pool.results[:stage]]
        arguments += [
            f"--simulation-mismatch-results={path}"
            for path in pool.mismatch_results[:stage]
        ]
        if stage == STAGES:
            arguments.append("--simulation-final")
        failed = _run(
            [programs["copy"], programs["plan"], *arguments], f"stage {stage}'s plan"
        )
        if failed is None:
            differs, _ = gate.plan_difference(
                plan.read_bytes(), pool.python[f"stage_{stage}_plan.binpb"].read_bytes()
            )
            if differs is not None:
                found.differences.append(f"stage {stage}'s planner's plan {differs}")
            else:
                found.plans += 1
            same, differ = _directories(
                requests,
                pool.python[f"stage_{stage}_plan_requests"],
                f"stage_{stage}_plan_requests",
            )
            found.requests += same
            found.differences += differ
            failed = _run(
                [
                    programs["merge"],
                    f"--manifest={plan}",
                    f"--requests={requests}",
                    f"--output={here / f'stage_{stage}.binpb'}",
                    f"--requests-output={here / f'requests_{stage}'}",
                    f"--mismatch-requests-output={here / f'mismatch_requests_{stage}'}",
                ],
                f"stage {stage}'s merge",
            )
        if failed is not None:
            found.differences.append(failed)
            found.seconds = time.monotonic() - start
            return found
        differs, _ = gate.plan_difference(
            (here / f"stage_{stage}.binpb").read_bytes(),
            pool.python[f"stage_{stage}.binpb"].read_bytes(),
        )
        if differs is not None:
            found.differences.append(f"stage {stage}'s plan {differs}")
        else:
            found.stages += 1
        for kind in ("requests", "mismatch_requests"):
            name = f"{kind}_{stage}"
            same, differ = _directories(here / name, pool.python[name], name)
            found.requests += same
            found.differences += differ
            if kind == "mismatch_requests":
                found.mismatch_requests += [
                    f"{stage}/{request}"
                    for request in sorted(gate.files(pool.python[name]))
                ]
    readings = here / "readings.binpb"
    arguments = [
        *pool.arguments,
        f"--simulation-manifest={here / f'stage_{STAGES}.binpb'}",
        *(f"--simulation-results={path}" for path in pool.results),
        *(f"--simulation-mismatch-results={path}" for path in pool.mismatch_results),
        f"--readings={readings}",
    ]
    failed = _run([programs["read"], *arguments], "the readings")
    if failed is not None:
        found.differences.append(failed)
    elif readings.read_bytes() != pool.readings.read_bytes():
        found.differences.append("the readings differ")
    else:
        found.readings += 1
    found.seconds = time.monotonic() - start
    shutil.rmtree(here)
    return found


def _sample(
    outputs: dict[str, dict[str, str]], root: Path
) -> tuple[str, Path, Path] | None:
    """The first pool, of every queried pool's plans and directories by its
    stem (`outputs`, `gate.outputs_of`'s), whose first stage's planner
    requested anything: its stem, and its planner's plan and requests in
    the execution root `root`, of which the gate's own checks modify
    copies. Of every pool, not only those that `--only` selects, which may
    request nothing; None where none does."""
    for stem, found in sorted(outputs.items()):
        if "stage_0_plan.binpb" not in found or "stage_0_plan_requests" not in found:
            continue
        requests = root / found["stage_0_plan_requests"]
        if gate.files(requests):
            return stem, root / found["stage_0_plan.binpb"], requests
    return None


def _self_checks(scratch: Path) -> list[str]:
    """This comparison's own negative checks, beside the gate's: a target
    among the options, an `--only` of no pool, a Rust directory not written
    against an empty Python one, a pool that failed at its first stage,
    which is attempted but not matched, and one whose planners' plans
    weren't all compared; and the gate's sample of a pool that `--only`
    doesn't select, where those that it selects request nothing. What isn't
    refused or found, each in its words."""
    missed: list[str] = []
    if not _refused(["//blocks/ota"]):
        missed.append("a target among the options")
    if _refused(["--jobs=15", "--local_resources=cpu=15"]):
        missed.append("the build's own options refused")
    try:
        _selected(["//a:b"], ["//a:c"])
        missed.append("an --only of no pool")
    except Refused:
        pass
    empty = scratch / "empty"
    empty.mkdir(parents=True)
    if not _directories(scratch / "absent", empty, "requests_0")[1]:
        missed.append("a Rust directory not written")
    if _directories(empty, empty, "requests_0")[1]:
        missed.append("an empty directory against itself refused")
    failed = Compared("//p:p", differences=["stage 0's plan failed (1): ValueError"])
    if failed.matched:
        missed.append("a pool refused at its first stage matched")
    if Compared("//p:p", plans=STAGES, stages=STAGES + 1, readings=1).matched:
        missed.append("a pool of a planner's plan not compared matched")
    if not Compared("//p:p", plans=STAGES + 1, stages=STAGES + 1, readings=1).matched:
        missed.append("a pool compared in full not matched")
    universe: dict[str, dict[str, str]] = {}
    for stem, requested in (("//a:empty", False), ("//a:full", True)):
        pool = scratch / stem.lstrip("/").replace(":", "_")
        (pool / "stage_0_plan_requests").mkdir(parents=True)
        (pool / "stage_0_plan.binpb").write_bytes(b"")
        if requested:
            (pool / "stage_0_plan_requests" / "r.binpb").write_bytes(b"")
        universe[stem] = {
            "stage_0_plan.binpb": str(pool.relative_to(scratch) / "stage_0_plan.binpb"),
            "stage_0_plan_requests": str(
                pool.relative_to(scratch) / "stage_0_plan_requests"
            ),
        }
    if (_sample(universe, scratch) or ("",))[0] != "//a:full":
        missed.append("the gate's sample of an unselected pool")
    if _sample({"//a:empty": universe["//a:empty"]}, scratch) is not None:
        missed.append("a sample of a pool that requests nothing")
    return missed


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--workers", type=int, default=8)
    # Pools to compare alone, by their stems (`//<package>:<name>_<pdk>`),
    # while debugging; the gate compares every pool.
    parser.add_argument("--only", action="append", default=[])
    parser.add_argument("bazel", nargs="*", help="Bazel build options, after --")
    args = parser.parse_args(argv)
    refused = _refused(args.bazel)
    if refused:
        print("\n".join(refused), file=sys.stderr)
        return 1
    workspace = Path(os.environ.get("BUILD_WORKSPACE_DIRECTORY", "."))
    pools = _query(
        workspace,
        f'kind("^symmetry_simulations rule$", ({SCOPE})) - '
        f'deps(kind("fails_to_build_test rule", ({SCOPE})), 1)',
    )
    readings = _query(workspace, f'kind("^_symmetry_readings rule$", ({SCOPE}))')
    inputs = _query(workspace, f'kind("^_symmetry_comparison_inputs rule$", ({SCOPE}))')
    stems = {_stem(found, POOL) for found in pools}
    problems = [
        f"{found}: no pool" for found in readings if _stem(found, READINGS) not in stems
    ] + [f"{found}: no pool" for found in inputs if _stem(found, INPUTS) not in stems]
    for stem in sorted(stems):
        if stem + READINGS not in readings:
            problems.append(f"{stem}{POOL}: no readings")
        if stem + INPUTS not in inputs:
            problems.append(f"{stem}{POOL}: no comparison inputs")
    if problems or not pools:
        print("\n".join(problems or ["no pools"]), file=sys.stderr)
        return 1
    print(
        f"Queried {len(pools)} pools, {len(readings)} readings targets, "
        f"{len(inputs)} comparison inputs."
    )
    try:
        selected = sorted(_selected(stems, args.only))
    except Refused as error:
        print(error, file=sys.stderr)
        return 1
    if args.only:
        print(f"Comparing {len(selected)} of them alone (--only).")
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as directory:
        scratch = Path(directory)
        missed = _self_checks(scratch / "own_checks")
        if missed:
            print(f"The comparison's own checks missed: {missed}", file=sys.stderr)
            return 1
        # The build, in one invocation, its log and its events in a
        # directory of its own, bound to it by its options and a nonce.
        bound = Path(tempfile.mkdtemp(prefix="invocation-", dir=scratch))
        events, log = bound / "events.json", bound / "execution_log.json"
        nonce = secrets.token_hex(16)
        # Every pool, of which the gate's own checks take their sample
        # (`_sample`); the readings and the inputs of those selected.
        targets = [
            *(stem + POOL for stem in sorted(stems)),
            *(stem + kind for stem in selected for kind in (READINGS, INPUTS)),
            *PROGRAMS.values(),
        ]
        (scratch / "targets.txt").write_text("\n".join(targets) + "\n")
        _bazel(
            workspace,
            "build",
            *args.bazel,
            "--output_groups=+gate_artifacts,+planner_artifacts",
            f"--execution_log_json_file={log}",
            f"--build_event_json_file={events}",
            f"--build_metadata={KEY}={nonce}",
            f"--target_pattern_file={scratch / 'targets.txt'}",
        )
        if not log.is_file() or not events.is_file():
            print(f"the build wrote no log or events in {bound}", file=sys.stderr)
            return 1
        build = gate.build_of(events.read_text())
        hits, ran = gate.simulations(log.read_text())
        print(
            f"Built in invocation {build.invocation}: {hits + ran} LedareSimulate "
            f"({hits} cache_hit, {ran} executed), its log and events in {bound}."
        )
        problems = gate.unbound(build, log, events, nonce, key=KEY)
        problems += gate.unbuilt(build, targets)
        simulated = gate.simulated(log.read_text())
        if simulated is not None:
            problems.append(simulated)
        root = Path(_bazel(workspace, "info", *args.bazel, "execution_root").strip())

        def default(target: str) -> list[str]:
            done = build.completed.get(label(target))
            return done.groups.get("default", []) if done is not None else []

        programs: dict[str, Path] = {}
        for name, target in PROGRAMS.items():
            found = [p for p in default(target) if Path(p).name == target.split(":")[1]]
            if len(found) != 1:
                problems.append(f"{target}: the build gives {found}")
                continue
            programs[name] = root / found[0]
        outputs_of: dict[str, dict[str, str]] = {}
        for stem in sorted(stems):
            pool = build.completed.get(label(stem + POOL))
            if pool is None:
                continue
            staged = [
                p
                for p in pool.groups.get("gate_artifacts", [])
                if Path(p).name.startswith("stage_")
            ]
            if not staged:
                problems.append(f"{stem}{POOL}: the build gives no stage")
                continue
            # The pool's directory in the output tree, its stages'.
            pool_directory = str(Path(staged[0]).parent)
            if not pool_directory.endswith((stem + POOL).lstrip("/").replace(":", "/")):
                problems.append(f"{stem}{POOL}: its stages are in {pool_directory}")
            problems += gate.unstaged(stem + POOL, STAGES, pool_directory, pool)
            outputs = gate.outputs_of(pool_directory, pool)
            empty = gate.unmaterialized(pool_directory, pool)
            problems += gate.absent(
                root,
                [p for p in outputs.values() if p.endswith(".binpb")],
                [
                    p
                    for p in outputs.values()
                    if not p.endswith(".binpb") and p not in empty
                ],
            )
            outputs_of[stem] = outputs
        pools_of: dict[str, Pool] = {}
        for stem in selected:
            pool = build.completed.get(label(stem + POOL))
            given = build.completed.get(label(stem + INPUTS))
            if pool is None or given is None or stem not in outputs_of:
                continue
            name = (stem + INPUTS).split(":")[1]
            listed = [
                p
                for p in given.groups.get("default", [])
                if Path(p).name == f"{name}.txt"
            ]
            if len(listed) != 1:
                problems.append(f"{stem}{INPUTS}: the build gives {listed}")
                continue
            try:
                pools_of[stem] = _pool(
                    stem + POOL,
                    (root / listed[0]).read_text(),
                    given,
                    pool,
                    outputs_of[stem],
                    default(stem + READINGS),
                    root,
                )
                problems += gate.absent(root, default(stem + READINGS), [])
            except Refused as error:
                problems.append(str(error))
        if problems:
            print("\n".join(problems[:40]), file=sys.stderr)
            return 1
        # The gate's own negative checks, on modified copies of the first
        # pool's first stage's planner's plan and requests that has any, of
        # every queried pool.
        sample = _sample(outputs_of, root)
        if sample is None:
            print("no pool requests anything to check the gate of", file=sys.stderr)
            return 1
        missed = gate.self_checks(
            sample[1].read_bytes(), sample[2], scratch / "gate_checks"
        )
        if missed:
            print(f"The gate's own checks missed: {missed}", file=sys.stderr)
            return 1
        print(f"Self-checks: every negative case found, of {sample[0]}{POOL}'s files.")
        compared: list[Compared] = []
        with concurrent.futures.ThreadPoolExecutor(args.workers) as workers:
            futures = [
                workers.submit(_compare, pools_of[stem], programs, scratch / "chains")
                for stem in selected
            ]
            for future in futures:
                compared.append(future.result())
    for found in compared:
        if found.differences:
            print(f"{found.label}:\n  " + "\n  ".join(found.differences))
    matched = [found for found in compared if found.matched]
    dealt = [request for found in matched for request in found.mismatch_requests]
    unique = {request.split("/", 1)[1] for request in dealt}
    by_stage = {
        stage: [request for request in dealt if request.startswith(f"{stage}/")]
        for stage in range(STAGES + 1)
    }
    print(
        f"Attempted {len(compared)} pools; {len(matched)} matched in full, "
        f"{len(compared) - len(matched)} differ or fail. Of those matched: "
        f"{sum(f.plans for f in matched)} planners' plans, "
        f"{sum(f.stages for f in matched)} merged plans, "
        f"{sum(f.requests for f in matched)} request files and "
        f"{sum(f.readings for f in matched)} readings alike. Monte Carlo "
        f"sessions: {len(dealt)} pool-stage requests of "
        f"{sum(bool(f.mismatch_requests) for f in matched)} pools, "
        f"{len(unique)} unique digests ("
        + ", ".join(
            f"stage {stage}: {len(found)} requests, "
            f"{len({r.split('/', 1)[1] for r in found})} unique"
            for stage, found in by_stage.items()
            if found
        )
        + ")."
    )
    slowest = sorted(compared, key=lambda f: -f.seconds)[:3]
    print(
        "Slowest chains: "
        + ", ".join(f"{found.label} {found.seconds:.1f} s" for found in slowest)
    )
    return 0 if len(matched) == len(compared) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
