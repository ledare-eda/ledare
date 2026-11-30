# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Step 7c's temporary comparison, which 7h removes (proposals/measurement_api.md,
step 7): the Rust planners of the electromigration check's pool and of the
hot carrier check's pool of channels, and the Rust program of the pools'
readings, held to what the Python planners and readings program wrote in
the build, on every pool of every block, Ledare's fixtures' and the
framework tests' blocks among them:

    bazel run //framework_tests/private:signoff_em_comparison -- \\
        [--jobs=<n>] [--timeout=<seconds>] [--universe=<query expression>] \\
        [--keep=<directory>] [-- <bazel build options>...]

It derives what it must compare apart from what it compares, by
`bazel query` of the rules' kinds over the universe: every
`electromigration_simulations` pool, every `channel_simulations` pool and
every `_pool_readings` target, none of a kind refused. It builds them in
one invocation of its own, which signoff_em_gate.py holds:

- its execution log and its build events in a directory of the
  invocation's own, even under `--keep`, the log bound to the invocation's
  ID by the events, whose options name its exact path, and by the
  comparison's metadata; options that build nothing, or that set what it
  sets, refused;
- no `LedareSimulate` in the log, run or served by a cache: the pools are
  built first, and the gate's build finds them built;
- every target that it asked for completed, each pool's merged plans and
  directories exactly its schedule's, and each file that it reads of the
  build, the readings', the descriptors', the coefficients' and the
  declarations', by the paths that the events give.

It reads each Python action's arguments with `bazel aquery`, and runs the
gate's own negative checks on modified copies of a pool's files. Then, for
each readings target, it plans the two pools that it reads, stage by
stage, with the Rust planners, through the planning tool and the merge
tool that the pools' actions run, on the Python pools' results, and holds:

- every stage's plan, the planner's and the merged one, the terminal stage's
  too, to the Python's, its wire bytes as written but for its top-level
  `Preparation.identity`, which the Rust binds to the pool's inputs
  (identity.proto's `PoolIdentity`) and which must be one per pool;
- every request that a stage's planner writes, and every merged session, to
  the Python's, byte for byte, a file of each name in each, no more;
- each of the nine checks' readings that the Rust program writes, of the
  Rust planners' last plans, to the Python's, byte for byte.

A pool, a stage or a file missing or extra fails it, as does any Rust
program that refuses; a refusal counts as nothing compared. It reports
what it attempted and what matched in full, apart, and exits 0 where
everything queried matched, 1 otherwise.
"""

from __future__ import annotations

import argparse
import filecmp
import json
import os
import secrets
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
from collections.abc import Sequence
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from pathlib import Path

from python.runfiles import runfiles

from framework_tests.private import signoff_em_gate as gate
from framework_tests.private.signoff_em_gate import Refused, label

UNIVERSE = "//blocks/... + //ledare/... + //framework_tests/..."

# Each pool's rule, with how many stages it plans in before its last
# (simulation.bzl's `_ELECTROMIGRATION_SCHEDULE` and `_CHANNEL_SCHEDULE`),
# and the flag of its answers.
POOLS = {
    "electromigration_simulations": (2, "--answers"),
    "channel_simulations": (1, "--pool-answers"),
}
READINGS = "_pool_readings"

# The checks whose readings each readings target writes (ledare.bzl's
# `_POOL_CHECKS`).
CHECKS = (
    "diode_bias",
    "electromigration",
    "high_voltage_wells",
    "hot_carriers",
    "narrow_poly",
    "poly_currents",
    "preferred_resistor_currents",
    "resistor_currents",
    "voltages",
)

# What the comparison reads of the build, which Bazel downloads: the pools'
# files, the readings, and the planners' and the readings' inputs.
DOWNLOAD = (
    r".*(_simulations/.*|_readings\.binpb|_circuit\.binpb|_parameters\.binpb"
    r"|_requirements\.binpb|_hooks_spec\.binpb|_answers\.binpb"
    r"|_declarations\.binpb|_coefficients\.binpb|/ledare/pdk/[^/]*\.binpb)"
)

# How long Bazel is given to stop after SIGINT, as `timeout -k 60` gives it.
KILL_GRACE_S = 60


@dataclass
class Tools:
    """The programs that the comparison runs, from its runfiles."""

    planners: dict[str, Path]
    readings: Path
    plan: Path
    merge: Path


@dataclass
class Counts:
    """What the comparison attempted and what of it matched in full, of
    targets and of pools by kind; the files that it found the same; and
    what differed."""

    attempted: int = 0
    matched: int = 0
    pools: dict[str, int] = field(default_factory=dict)
    matched_pools: dict[str, int] = field(default_factory=dict)
    stages: int = 0
    plans: int = 0
    requests: int = 0
    sessions: int = 0
    readings: int = 0
    differences: list[str] = field(default_factory=list)
    lock: threading.Lock = field(default_factory=threading.Lock)

    def add(self, other: Counts) -> None:
        with self.lock:
            self.attempted += other.attempted
            self.matched += other.matched
            for kind, count in other.pools.items():
                self.pools[kind] = self.pools.get(kind, 0) + count
            for kind, count in other.matched_pools.items():
                self.matched_pools[kind] = self.matched_pools.get(kind, 0) + count
            self.stages += other.stages
            self.plans += other.plans
            self.requests += other.requests
            self.sessions += other.sessions
            self.readings += other.readings
            self.differences.extend(other.differences)


class Bazel:
    """Bazel in the workspace, each command stopped by SIGINT at the
    comparison's deadline, as `timeout -s INT` stops it."""

    def __init__(
        self, workspace: Path, deadline: float, options: Sequence[str]
    ) -> None:
        self.workspace = workspace
        self.deadline = deadline
        self.options = list(options)
        self.program = os.environ.get("BAZEL") or "bazel"

    def run(self, command: str, *arguments: str, build_options: bool = True) -> str:
        """`bazel <command> <arguments>`'s standard output; refused where it
        fails or runs past the deadline."""
        given = [
            self.program,
            command,
            *(self.options if build_options else []),
            *arguments,
        ]
        process = subprocess.Popen(
            given, cwd=self.workspace, stdout=subprocess.PIPE, text=True
        )
        try:
            out, _ = process.communicate(
                timeout=max(1.0, self.deadline - time.monotonic())
            )
        except subprocess.TimeoutExpired:
            process.send_signal(signal.SIGINT)
            try:
                process.communicate(timeout=KILL_GRACE_S)
            except subprocess.TimeoutExpired:
                process.kill()
                process.communicate()
            raise Refused(f"bazel {command} ran past the deadline") from None
        if process.returncode != 0:
            raise Refused(f"bazel {command} exited {process.returncode}")
        return out


def queried(bazel: Bazel, expression: str) -> list[str]:
    """The targets of `expression`, by `bazel query`."""
    found = bazel.run("query", expression, "--output=label", build_options=False)
    return sorted(line for line in found.splitlines() if line)


def of_kind(bazel: Bazel, kind: str, universe: str) -> list[str]:
    """The targets of rule kind `kind` in `universe`."""
    return queried(bazel, f'kind("^{kind} rule$", {universe})')


@dataclass
class Action:
    """A Python action of the build: its target, its mnemonic and its
    arguments."""

    target: str
    mnemonic: str
    arguments: list[str]


def flag(arguments: Sequence[str], name: str) -> list[str]:
    """The values of `--<name>=...` in `arguments`, in their order."""
    prefix = f"--{name}="
    return [
        argument[len(prefix) :] for argument in arguments if argument.startswith(prefix)
    ]


def one(arguments: Sequence[str], name: str) -> str:
    """The one value of `--<name>=...` in `arguments`."""
    found = flag(arguments, name)
    if len(found) != 1:
        raise Refused(f"--{name} given {len(found)} times: {arguments}")
    return found[0]


def actions(bazel: Bazel, targets: Sequence[str], directory: Path) -> list[Action]:
    """The planning and readings actions of `targets`, by `bazel aquery`."""
    expression = directory / "aquery.txt"
    expression.write_text(
        'mnemonic("^(LedarePlan|LedarePoolReadings)$", set('
        + " ".join(targets)
        + "))\n"
    )
    found = json.loads(
        bazel.run("aquery", f"--query_file={expression}", "--output=jsonproto")
    )
    labels = {target["id"]: target["label"] for target in found.get("targets", [])}
    return [
        Action(
            labels[action["targetId"]], action["mnemonic"], list(action["arguments"])
        )
        for action in found.get("actions", [])
    ]


@dataclass
class Pool:
    """A Python pool of the build: its target, its rule's kind, its stages'
    planning actions' arguments, in their order, its directory, and the
    paths of its plans and its directories in the execution root, each by
    its name, as the build's events give them (`gate.outputs_of`)."""

    target: str
    kind: str
    stages: list[list[str]]
    directory: Path
    outputs: dict[str, str] = field(default_factory=dict)


class Comparison:
    """One readings target's comparison: its two pools planned by the Rust
    planners and its readings written by the Rust program, each held to the
    Python's."""

    def __init__(
        self, tools: Tools, root: Path, files_of: dict[str, list[str]]
    ) -> None:
        self.tools = tools
        self.root = root
        self.files_of = files_of
        self.counts = Counts()

    def path(self, given: str) -> Path:
        """`given`, a path of the execution root, as the comparison reads it."""
        return self.root / given

    def differ(self, words: str) -> None:
        self.counts.differences.append(words)

    def run(self, given: list[str], what: str) -> bool:
        """Runs `given` in the execution root, as an action runs, its
        relative paths the Python action's; a difference where it refuses."""
        done = subprocess.run(
            given, cwd=self.root, capture_output=True, text=True, check=False
        )
        if done.returncode != 0:
            self.differ(
                f"{what}: exited {done.returncode}: {done.stderr.strip()[-2000:]}"
            )
            return False
        return True

    def pdk_files(self, pdk: str) -> list[str]:
        """The descriptor and the coefficients of the stress of `pdk`, as
        the Rust programs take them."""
        found = [f"--descriptor={self.files_of['descriptor:' + pdk][0]}"]
        found += [
            f"--stress-coefficients={path}"
            for path in self.files_of.get("stress:" + pdk, [])
        ]
        return found

    def same_directory(self, ours: Path, theirs: Path, what: str) -> int:
        """How many files of `ours` and `theirs` were compared, each a file
        of each name, the same bytes; a difference otherwise."""
        difference, compared = gate.directory_difference(ours, theirs)
        if difference is not None:
            self.differ(f"{what}: {difference}")
        return compared

    def same_plan(
        self, ours: Path, theirs: Path, what: str, identities: set[bytes]
    ) -> bool:
        """Whether plan `ours` is `theirs`, both there, its wire bytes as
        written but its top-level identity, which it keeps in `identities`."""
        for given in (ours, theirs):
            if not given.is_file():
                self.differ(f"{what}: {given} is no file")
                return False
        difference, identity = gate.plan_difference(
            ours.read_bytes(), theirs.read_bytes()
        )
        identities.add(identity)
        if difference is not None:
            self.differ(f"{what}: {difference}")
            return False
        return True

    def theirs(self, pool: Pool, name: str) -> Path:
        """The Python pool's plan or directory `name`, by its path that the
        build's events give; a path that isn't there, which no comparison
        finds the same, where they give none."""
        found = pool.outputs.get(name)
        if found is None:
            self.differ(f"{pool.target}: the build gave no {name}")
            return self.root / "missing" / pool.target.lstrip("/") / name
        return self.path(found)

    def pool(self, pool: Pool, planner: Path, out: Path) -> Path | None:
        """Plans `pool` with the Rust `planner` in `out`, each stage held to
        the Python's, by the paths of its outputs that the build's events
        give; its last merged plan, or None where it can't go on."""
        out.mkdir()
        self.counts.pools[pool.kind] = self.counts.pools.get(pool.kind, 0) + 1
        differences = len(self.counts.differences)
        identities: set[bytes] = set()
        last = len(pool.stages) - 1
        for stage, python in enumerate(pool.stages):
            arguments = [
                argument
                for argument in python
                if not argument.startswith(
                    (
                        "--generator=",
                        "--spec=",
                        "--simulation-plan-out=",
                        "--simulation-requests-out=",
                        "--simulation-previous=",
                    )
                )
            ]
            spec = flag(python, "spec")
            arguments += [f"--spec-file={found.partition(':')[2]}" for found in spec]
            arguments += self.pdk_files(one(python, "pdk"))
            plan = out / f"stage_{stage}_plan.binpb"
            requests = out / f"stage_{stage}_plan_requests"
            arguments += [
                f"--simulation-plan-out={plan}",
                f"--simulation-requests-out={requests}",
            ]
            if stage:
                arguments.append(f"--simulation-previous={out}/stage_{stage - 1}.binpb")
            what = f"{pool.target} stage {stage}"
            if not self.run(
                [str(self.tools.plan), str(planner), *arguments], f"{what}: planning"
            ):
                return None
            if not self.same_plan(
                plan,
                self.theirs(pool, f"stage_{stage}_plan.binpb"),
                f"{what}: plan",
                identities,
            ):
                return None
            self.counts.plans += 1
            self.counts.requests += self.same_directory(
                requests,
                self.theirs(pool, f"stage_{stage}_plan_requests"),
                f"{what}: requests",
            )
            merged = out / f"stage_{stage}.binpb"
            if not self.run(
                [
                    str(self.tools.merge),
                    f"--manifest={plan}",
                    f"--requests={requests}",
                    f"--output={merged}",
                    f"--requests-output={out}/requests_{stage}",
                    f"--mismatch-requests-output={out}/mismatch_requests_{stage}",
                ],
                f"{what}: merging",
            ):
                return None
            if not self.same_plan(
                merged,
                self.theirs(pool, f"stage_{stage}.binpb"),
                f"{what}: merged",
                identities,
            ):
                return None
            for kind in ("requests", "mismatch_requests"):
                self.counts.sessions += self.same_directory(
                    out / f"{kind}_{stage}",
                    self.theirs(pool, f"{kind}_{stage}"),
                    f"{what}: {kind}",
                )
            self.counts.stages += 1
            if stage == last and "--simulation-final" not in python:
                self.differ(f"{what}: the Python's last stage isn't final")
        if len(identities) != 1 or not next(iter(identities)):
            self.differ(
                f"{pool.target}: its stages' identities aren't one: {len(identities)}"
            )
            return None
        if len(self.counts.differences) == differences:
            self.counts.matched_pools[pool.kind] = (
                self.counts.matched_pools.get(pool.kind, 0) + 1
            )
        return out / f"stage_{last}.binpb"

    def readings(
        self,
        python: list[str],
        manifests: dict[str, Path],
        declarations: Path | None,
        out: Path,
    ) -> None:
        """Writes the readings with the Rust program, of the Rust planners'
        last plans, `manifests`, each held to the Python's."""
        arguments: list[str] = []
        written: dict[str, Path] = {}
        for argument in python:
            name, _, value = argument.partition("=")
            if name == "--generator":
                continue
            if name == "--spec":
                arguments.append(f"--spec-file={value.partition(':')[2]}")
            elif name == "--simulation-manifest":
                arguments.append(
                    f"--simulation-manifest={manifests['electromigration_simulations']}"
                )
            elif name == "--channel-manifest":
                arguments.append(
                    f"--channel-manifest={manifests['channel_simulations']}"
                )
            elif name == "--readings":
                check, _, path = value.partition("=")
                written[check] = self.path(path)
                arguments.append(f"--readings={check}={out / check}.binpb")
            else:
                arguments.append(argument)
        arguments += self.pdk_files(one(python, "pdk"))
        if declarations is not None:
            arguments.append(f"--declarations={declarations}")
        if set(written) != set(CHECKS):
            self.differ(f"{one(python, 'block')}: the Python reads {sorted(written)}")
            return
        if not self.run(
            [str(self.tools.readings), *arguments],
            f"{one(python, 'circuit')}: readings",
        ):
            return
        for check, theirs in sorted(written.items()):
            if filecmp.cmp(out / f"{check}.binpb", theirs, shallow=False):
                self.counts.readings += 1
            else:
                self.differ(f"{theirs}: differs")


def runfile(found: runfiles.Runfiles, rlocation: str) -> Path:
    located = found.Rlocation(rlocation)
    if located is None or not Path(located).exists():
        raise Refused(f"{rlocation} is not in the runfiles")
    return Path(located)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--em-planner", required=True)
    parser.add_argument("--channels-planner", required=True)
    parser.add_argument("--readings-program", required=True)
    parser.add_argument("--plan-tool", required=True)
    parser.add_argument("--merge-tool", required=True)
    # How many pools are compared at once; each runs one program at a time,
    # the readings' program's peak the largest (the MR measures it).
    parser.add_argument("--jobs", type=int, default=8)
    parser.add_argument("--timeout", type=int, default=7000)
    parser.add_argument("--universe", default=UNIVERSE)
    parser.add_argument("--keep")
    given, rest = parser.parse_known_args(argv)
    if rest and rest[0] == "--":
        rest = rest[1:]
    if not 1 <= given.jobs <= 64:
        parser.error("--jobs is from 1 to 64")
    refused = gate.refused_options(rest)
    if refused:
        parser.error("; ".join(refused))
    workspace = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
    if not workspace:
        parser.error("run it with bazel run")
    found = runfiles.Create()
    if found is None:
        raise Refused("no runfiles")
    tools = Tools(
        planners={
            "electromigration_simulations": runfile(found, given.em_planner),
            "channel_simulations": runfile(found, given.channels_planner),
        },
        readings=runfile(found, given.readings_program),
        plan=runfile(found, given.plan_tool),
        merge=runfile(found, given.merge_tool),
    )
    bazel = Bazel(Path(workspace), time.monotonic() + given.timeout, rest)
    with tempfile.TemporaryDirectory(prefix="signoff-em-comparison-") as scratch:
        kept = Path(given.keep) if given.keep else Path(scratch)
        kept.mkdir(parents=True, exist_ok=True)
        # A directory of this run's own, its build's log and events among
        # its files, apart from any earlier run's that `--keep` kept.
        directory = Path(tempfile.mkdtemp(prefix="run-", dir=kept))
        print(f"its files in {directory}", flush=True)
        return compare(bazel, tools, given.universe, given.jobs, directory)


def compare(
    bazel: Bazel, tools: Tools, universe: str, jobs: int, directory: Path
) -> int:
    # What must be compared, apart from what is; a universe that selects
    # none of a kind selects nothing to compare.
    required = {kind: of_kind(bazel, kind, universe) for kind in (*POOLS, READINGS)}
    for kind, targets in required.items():
        print(f"{kind}: {len(targets)} targets queried", flush=True)
        if not targets:
            raise Refused(f"the universe {universe} selects no {kind} target")
    found_actions = actions(
        bazel, [t for targets in required.values() for t in targets], directory
    )

    pools: dict[str, Pool] = {}
    by_directory: dict[Path, str] = {}
    plans: dict[str, list[list[str]]] = {}
    readings: dict[str, list[str]] = {}
    for action in found_actions:
        if action.mnemonic == "LedarePlan":
            plans.setdefault(action.target, []).append(action.arguments[2:])
        elif action.target in readings:
            raise Refused(f"{action.target}: two readings actions")
        else:
            readings[action.target] = action.arguments[1:]
    problems: list[str] = []
    for kind, (stages, _) in POOLS.items():
        for target in required[kind]:
            found = plans.get(target, [])
            order = sorted(
                found,
                key=lambda arguments: Path(one(arguments, "simulation-plan-out")).name,
            )
            names = [
                Path(one(arguments, "simulation-plan-out")).name for arguments in order
            ]
            if names != [f"stage_{stage}_plan.binpb" for stage in range(stages + 1)]:
                problems.append(f"{target}: planned stages {names}")
                continue
            pool_directory = Path(one(order[0], "simulation-plan-out")).parent
            pools[target] = Pool(target, kind, order, pool_directory)
            by_directory[pool_directory] = target
    if set(readings) != set(required[READINGS]):
        problems.append(
            f"readings actions of {len(readings)} targets, not the {len(required[READINGS])} queried"
        )

    # The files that the Rust programs take beside the Python's: each PDK's
    # descriptor and the coefficients of its estimates of the stress.
    pdks = sorted({one(arguments, "pdk") for arguments in readings.values()})
    stress = queried(bazel, 'attr(name, "_coefficients_binpb$", //ledare/pdk:*)')
    file_targets: dict[str, list[str]] = {
        "descriptor:" + pdk: [f"//ledare/pdk:{pdk}_descriptor_binpb"] for pdk in pdks
    }
    for pdk in pdks:
        file_targets["stress:" + pdk] = [
            found for found in stress if found.partition(":")[2].startswith(pdk + "_")
        ]
    # A parent's declarations, whose instances name the children that the
    # electromigration check's readings record.
    declared: dict[str, str] = {}
    for target, arguments in readings.items():
        if flag(arguments, "child"):
            package = target.partition(":")[0]
            stem = Path(one(arguments, "circuit")).name.removesuffix("_circuit.binpb")
            declared[target] = f"{package}:{stem}_schematic_circuit"

    # The build, in one invocation, its log and its events in a directory
    # of its own, bound to it by its options and its metadata.
    invocation = Path(tempfile.mkdtemp(prefix="invocation-", dir=directory))
    events, log = invocation / "events.json", invocation / "execution_log.json"
    nonce = secrets.token_hex(16)
    targets = directory / "targets.txt"
    built_targets = [
        *required["electromigration_simulations"],
        *required["channel_simulations"],
        *required[READINGS],
        *(found for labels in file_targets.values() for found in labels),
        *sorted(set(declared.values())),
    ]
    targets.write_text("\n".join(built_targets) + "\n")
    bazel.run(
        "build",
        "--output_groups=+gate_artifacts,+planner_artifacts,+declarations",
        f"--remote_download_regex={DOWNLOAD}",
        f"--execution_log_json_file={log}",
        f"--build_event_json_file={events}",
        f"--build_metadata=SIGNOFF_EM_COMPARISON={nonce}",
        f"--target_pattern_file={targets}",
    )
    if not log.is_file() or not events.is_file():
        raise Refused(f"the build wrote no execution log or events in {invocation}")
    build = gate.build_of(events.read_text())
    hits, ran = gate.simulations(log.read_text())
    print(
        f"build {build.invocation}: {hits + ran} LedareSimulate ({hits} cache_hit, "
        f"{ran} executed), its log and events in {invocation}",
        flush=True,
    )
    problems += gate.unbound(build, log, events, nonce)
    problems += gate.unbuilt(build, built_targets)
    simulated = gate.simulated(log.read_text())
    if simulated is not None:
        problems.append(simulated)
    root = Path(bazel.run("info", "execution_root").strip())

    # Each file that the comparison reads of the build, by the paths that
    # its events give, each there: each pool's plans, its planner's and the
    # merged ones, and its directories exactly its schedule's, each
    # readings target's files those that its action writes, and the
    # descriptors', the coefficients' and the declarations'.
    def default(target: str, group: str = "default") -> list[str]:
        done = build.completed.get(label(target))
        return done.groups.get(group, []) if done is not None else []

    for target, pool in sorted(pools.items()):
        done = build.completed.get(label(target))
        if done is not None:
            problems += gate.unstaged(
                target, POOLS[pool.kind][0], str(pool.directory), done
            )
            pool.outputs = gate.outputs_of(str(pool.directory), done)
            empty = gate.unmaterialized(str(pool.directory), done)
            problems += gate.absent(
                root,
                [p for p in pool.outputs.values() if p.endswith(".binpb")],
                [
                    p
                    for p in pool.outputs.values()
                    if not p.endswith(".binpb") and p not in empty
                ],
            )
    for target, arguments in sorted(readings.items()):
        written = sorted(
            value.partition("=")[2] for value in flag(arguments, "readings")
        )
        if written != default(target):
            problems.append(
                f"{target}: its action writes {written}, the build {default(target)}"
            )
        problems += gate.absent(root, default(target), [])
    files_of = {
        key: [path for found in labels for path in default(found)]
        for key, labels in file_targets.items()
    }
    for key, paths in files_of.items():
        if key.startswith("descriptor:") and len(paths) != 1:
            problems.append(f"{key}: {len(paths)} files")
        problems += gate.absent(root, paths, [])
    declarations: dict[str, Path] = {}
    for target, schematic in declared.items():
        found = default(schematic, "declarations")
        if len(found) != 1:
            problems.append(f"{target}: {schematic} gives {len(found)} declarations")
            continue
        problems += gate.absent(root, found, [])
        declarations[target] = root / found[0]

    # Each readings target reads one pool of each kind, each pool one
    # readings target's.
    read: dict[str, dict[str, Pool]] = {}
    of_pool: dict[str, str] = {}
    for target, arguments in sorted(readings.items()):
        read[target] = {}
        for kind, name in (
            ("electromigration_simulations", "simulation-manifest"),
            ("channel_simulations", "channel-manifest"),
        ):
            pool_target = by_directory.get(Path(one(arguments, name)).parent)
            if pool_target is None:
                problems.append(f"{target}: reads no queried pool by --{name}")
                continue
            if of_pool.setdefault(pool_target, target) != target:
                problems.append(
                    f"{pool_target}: read by {of_pool[pool_target]} and {target}"
                )
            read[target][kind] = pools[pool_target]
    unread = sorted(set(pools) - set(of_pool))
    if unread:
        problems.append(f"pools that no readings target reads: {unread[:5]}")
    if problems:
        for problem in problems:
            print(problem, file=sys.stderr)
        return 1

    # The gate's own negative checks, on modified copies of the first pool's
    # first stage's planner's plan and requests that has any, by their
    # events' paths.
    sample = next(
        (
            pool
            for _, pool in sorted(pools.items())
            if gate.files(root / pool.outputs["stage_0_plan_requests"])
        ),
        None,
    )
    if sample is None:
        raise Refused("no pool requests anything, of which to check the gate")
    missed = gate.self_checks(
        (root / sample.outputs["stage_0_plan.binpb"]).read_bytes(),
        root / sample.outputs["stage_0_plan_requests"],
        directory / "self_checks",
    )
    if missed:
        raise Refused(f"the gate's own negative checks missed: {missed}")
    shutil.rmtree(directory / "self_checks")
    print(
        f"the gate's negative checks, of {sample.target}'s files, all found", flush=True
    )

    counts = Counts()

    def one_target(target: str) -> None:
        comparison = Comparison(tools, root, files_of)
        comparison.counts.attempted = 1
        out = directory / target.lstrip("/").replace("/", "_").replace(":", "__")
        out.mkdir()
        manifests: dict[str, Path] = {}
        for kind, pool in read[target].items():
            last = comparison.pool(pool, tools.planners[kind], out / kind)
            if last is not None:
                manifests[kind] = last
        if len(manifests) == len(POOLS):
            (out / "readings").mkdir()
            readings_before = comparison.counts.readings
            comparison.readings(
                readings[target], manifests, declarations.get(target), out / "readings"
            )
            if (
                not comparison.counts.differences
                and comparison.counts.readings - readings_before == len(CHECKS)
            ):
                comparison.counts.matched = 1
        counts.add(comparison.counts)
        # What differed is kept, to be looked at.
        if not comparison.counts.differences:
            shutil.rmtree(out, ignore_errors=True)

    started = time.monotonic()
    with ThreadPoolExecutor(max_workers=jobs) as pool_of:
        list(pool_of.map(one_target, sorted(read)))
    em, channels = "electromigration_simulations", "channel_simulations"
    print(
        f"attempted {counts.attempted} of {len(required[READINGS])} readings targets, "
        f"{counts.pools.get(em, 0)} of {len(required[em])} electromigration pools and "
        f"{counts.pools.get(channels, 0)} of {len(required[channels])} channels' pools; "
        f"matched in full {counts.matched} targets, {counts.matched_pools.get(em, 0)} "
        f"electromigration pools and {counts.matched_pools.get(channels, 0)} channels' "
        f"pools ({counts.stages} stages, {counts.plans} plans, {counts.requests} "
        f"requests, {counts.sessions} merged sessions and {counts.readings} readings "
        f"files the same) in {time.monotonic() - started:.0f} s: "
        f"{len(counts.differences)} differences",
        flush=True,
    )
    for difference in sorted(counts.differences)[:50]:
        print(difference, file=sys.stderr)
    complete = (
        counts.matched == len(required[READINGS])
        and counts.matched_pools.get(em, 0) == len(required[em])
        and counts.matched_pools.get(channels, 0) == len(required[channels])
        and counts.readings == len(required[READINGS]) * len(CHECKS)
    )
    if not complete and not counts.differences:
        print("not everything queried was compared", file=sys.stderr)
    return 0 if complete and not counts.differences else 1


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except Refused as refused:
        print(f"signoff_em_comparison: {refused}", file=sys.stderr)
        sys.exit(1)
