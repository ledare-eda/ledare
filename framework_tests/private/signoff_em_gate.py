# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What step 7c's comparison holds its own build and what it compares to
(signoff_em_comparison.py), which 7h removes with it, apart from the
comparison so that its test holds each check to synthetic logs, build
events and modified copies of files (signoff_em_gate_test.py), and the
comparison runs the same negative checks on the build's files before it
compares (`self_checks`):

- the Bazel options that the comparison refuses: those that build nothing,
  or that would replace what it builds or logs (`refused_options`);
- its build's events (`Build`, `build_of`), which must be of the one
  invocation that wrote its execution log, of its options' exact path, in
  a directory of the invocation's own, and that built every target that it
  asked for (`unbound`, `unbuilt`);
- the execution log, in which no `LedareSimulate` may be, cache hits too
  (`simulations`, `simulated`);
- each pool's stages, its planner's plans and requests and the merged
  ones, and its directories, exactly the schedule's (`unstaged`), the path
  of each that the comparison reads, the events' (`outputs_of`), and each
  there, but a directory of results that the events give no file of
  (`unmaterialized`, `absent`);
- a plan held to another byte for byte, its wire bytes as written, but its
  top-level identity (`plan_difference`), and a directory of files to
  another, both there (`directory_difference`).
"""

from __future__ import annotations

import filecmp
import json
import os
from collections.abc import Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any


class Refused(Exception):
    """What the comparison can't go on from: its words."""


# What the comparison refuses of the options given to its Bazel commands:
# those that build nothing (`--nobuild`, `--build=false`,
# `--check_up_to_date`, `--build_tests_only` of targets that are no
# tests), and those of what the comparison sets itself.
_REFUSED = (
    "--nobuild",
    "--build=",
    "--build_tests_only",
    "--check_up_to_date",
    "--check_tests_up_to_date",
    "--execution_log",
    "--experimental_execution_log",
    "--build_event",
    "--bes_",
    "--target_pattern_file",
    "--output_groups",
    "--remote_download",
    "--build_metadata",
)


def refused_options(options: Sequence[str]) -> list[str]:
    """Of `options`, given to the comparison's Bazel commands, those that it
    refuses, each in its words."""
    return [
        f"{option}: the comparison sets what it builds and logs, and builds it"
        for option in options
        if option.startswith(_REFUSED)
    ]


def simulations(log: str) -> tuple[int, int]:
    """Of the JSON execution log `log`, concatenated `SpawnExec` objects, how
    many `LedareSimulate` spawns a cache served, and how many ran."""
    decoder = json.JSONDecoder()
    at, hits, ran = 0, 0, 0
    while True:
        while at < len(log) and log[at].isspace():
            at += 1
        if at >= len(log):
            return hits, ran
        spawn, at = decoder.raw_decode(log, at)
        if spawn.get("mnemonic") != "LedareSimulate":
            continue
        if spawn.get("cacheHit") or spawn.get("remoteCacheHit"):
            hits += 1
        else:
            ran += 1


def simulated(log: str) -> str | None:
    """Why the build of the JSON execution log `log` isn't the gate's: any
    `LedareSimulate` in it, served by a cache or run; None where none is."""
    hits, ran = simulations(log)
    if hits + ran:
        return (
            f"the build's execution log holds {hits + ran} LedareSimulate "
            f"({hits} cache_hit, {ran} executed); the gate's holds none: build the "
            "pools first, then run the comparison again"
        )
    return None


@dataclass
class Completed:
    """A target that the build completed: whether it succeeded, the files of
    each of its output groups, and its directories, each by its path in the
    execution root."""

    success: bool
    groups: dict[str, list[str]] = field(default_factory=dict)
    directories: list[str] = field(default_factory=list)


@dataclass
class Build:
    """What a build's events say: its invocation's ID, its options as Bazel
    took them (its canonical command line's), its metadata, each target
    that it completed by its label, and whether it succeeded."""

    invocation: str
    options: list[str]
    metadata: dict[str, str]
    completed: dict[str, Completed]
    succeeded: bool


def label(given: str) -> str:
    """A label as `bazel query` writes it, of one as Bazel's events or
    Starlark's `str` write it."""
    return "//" + given.lstrip("@").removeprefix("//")


def _path(file: dict[str, Any]) -> str:
    """A file's or a directory's path in the execution root, of its event."""
    return "/".join([*file.get("pathPrefix", []), file["name"]])


def build_of(events: str) -> Build:
    """The build of the JSON build events `events`, one per line; refused
    where they hold no invocation or no canonical command line. A target's
    aspects' completions are left out."""
    parsed = [json.loads(line) for line in events.splitlines() if line.strip()]
    sets: dict[str, dict[str, Any]] = {}
    for event in parsed:
        if "namedSet" in event["id"]:
            sets[str(event["id"]["namedSet"]["id"])] = event["namedSetOfFiles"]

    def files_of(ids: list[str]) -> list[str]:
        found: list[str] = []
        seen: set[str] = set()
        stack = list(ids)
        while stack:
            at = stack.pop()
            if at in seen:
                continue
            seen.add(at)
            given = sets.get(at)
            if given is None:
                raise Refused(f"the build's events name no file set {at}")
            found += [_path(file) for file in given.get("files", [])]
            stack += [str(s["id"]) for s in given.get("fileSets", [])]
        return sorted(found)

    invocation: str | None = None
    options: list[str] | None = None
    metadata: dict[str, str] = {}
    completed: dict[str, Completed] = {}
    succeeded = False
    for event in parsed:
        key = event["id"]
        if "started" in key:
            invocation = str(event["started"]["uuid"])
        elif (
            key.get("structuredCommandLine", {}).get("commandLineLabel") == "canonical"
        ):
            options = [
                option["combinedForm"]
                for section in event["structuredCommandLine"]["sections"]
                if section["sectionLabel"] == "command options"
                for option in section.get("optionList", {}).get("option", [])
            ]
        elif "buildMetadata" in key:
            metadata = dict(event.get("buildMetadata", {}).get("metadata", {}))
        elif "targetCompleted" in key and "aspect" not in key["targetCompleted"]:
            done = event.get("completed", {})
            completed[label(key["targetCompleted"]["label"])] = Completed(
                success=bool(done.get("success")),
                groups={
                    group["name"]: files_of(
                        [str(s["id"]) for s in group.get("fileSets", [])]
                    )
                    for group in done.get("outputGroup", [])
                },
                directories=sorted(_path(d) for d in done.get("directoryOutput", [])),
            )
        elif "buildFinished" in key:
            succeeded = bool(event["finished"].get("overallSuccess"))
    if invocation is None or options is None:
        raise Refused("the build's events hold no started event or canonical options")
    return Build(invocation, options, metadata, completed, succeeded)


# The effective options of a build that builds nothing.
_BUILDS_NOTHING = (
    "--nobuild",
    "--build=0",
    "--build=false",
    "--build=no",
    "--check_up_to_date",
    "--check_up_to_date=1",
    "--check_up_to_date=true",
    "--check_up_to_date=yes",
    "--build_tests_only",
    "--build_tests_only=1",
    "--build_tests_only=true",
    "--build_tests_only=yes",
)


def unbound(
    build: Build,
    log: Path,
    events: Path,
    nonce: str,
    key: str = "SIGNOFF_EM_COMPARISON",
) -> list[str]:
    """Why `build` isn't the invocation that wrote the execution log `log`
    and the events `events`, both in a directory of its own, of the
    comparison's metadata `nonce`, by its key `key` (step 7d's symmetry
    comparison gives its own), which built what it was asked to: each in
    its words; none where it is."""
    found: list[str] = []
    logs = [o for o in build.options if o.startswith("--execution_log_json_file=")]
    if logs != [f"--execution_log_json_file={log}"]:
        found.append(
            f"invocation {build.invocation} wrote the execution logs {logs}, not {log}"
        )
    written = [o for o in build.options if o.startswith("--build_event_json_file=")]
    if written != [f"--build_event_json_file={events}"]:
        found.append(f"invocation {build.invocation} wrote the events {written}")
    if build.metadata.get(key) != nonce:
        found.append(
            f"invocation {build.invocation} is of the metadata {build.metadata}, "
            f"not the comparison's {nonce}"
        )
    nothing = [o for o in build.options if o in _BUILDS_NOTHING]
    if nothing:
        found.append(f"invocation {build.invocation} builds nothing: {nothing}")
    if not build.succeeded:
        found.append(f"invocation {build.invocation} failed")
    return found


def unbuilt(build: Build, labels: Sequence[str]) -> list[str]:
    """Of `labels`, those that `build` didn't complete, or completed but
    failed, each in its words."""
    found: list[str] = []
    for given in labels:
        done = build.completed.get(label(given))
        if done is None:
            found.append(f"{given}: the build didn't complete it")
        elif not done.success:
            found.append(f"{given}: the build failed it")
    return found


def _produced(done: Completed) -> list[str]:
    """The files of a pool's stages that the build completed: each stage's
    planner's (`planner_artifacts`) and the merged ones (`gate_artifacts`)."""
    return [
        *done.groups.get("planner_artifacts", []),
        *done.groups.get("gate_artifacts", []),
    ]


def unstaged(target: str, stages: int, directory: str, done: Completed) -> list[str]:
    """Why the pool `target`, of `stages` stages before its last, in
    `directory`, isn't as its schedule plans it, by what the build completed
    of it: its plans, each stage's planner's (`planner_artifacts`) and
    merged one (`gate_artifacts`), and no other file in `directory`; its
    directories, each stage's planner's requests, its merged requests of
    either models, and the results of each but the last, all in
    `directory`, and no other; no file of its stages' outside them."""
    found: list[str] = []
    every = range(stages + 1)
    requested = {f"{directory}/stage_{stage}_plan_requests" for stage in every} | {
        f"{directory}/{kind}_{stage}"
        for kind in ("requests", "mismatch_requests")
        for stage in every
    }
    directories = requested | {
        f"{directory}/{kind}_{stage}"
        for kind in ("results", "mismatch_results")
        for stage in range(stages)
    }
    produced = _produced(done)
    plans = sorted(p for p in produced if Path(p).parent == Path(directory))
    wanted = sorted(
        f"{directory}/stage_{stage}{kind}.binpb"
        for stage in every
        for kind in ("", "_plan")
    )
    if plans != wanted:
        found.append(f"{target}: the build's stages {plans}, not {wanted}")
    outside = sorted(
        p for p in produced if p not in plans and str(Path(p).parent) not in requested
    )
    if outside:
        found.append(
            f"{target}: the build's stages' files {outside[:5]} outside its own"
        )
    if set(done.directories) != directories:
        found.append(
            f"{target}: the build's directories {sorted(set(done.directories) - directories)} "
            f"extra, {sorted(directories - set(done.directories))} missing"
        )
    return found


def outputs_of(directory: str, done: Completed) -> dict[str, str]:
    """The plans and the directories of a pool in `directory` that the build
    completed (`unstaged`'s), each by its name, of its path in the
    execution root, as the build's events give it."""
    named = {
        Path(p).name: p for p in _produced(done) if Path(p).parent == Path(directory)
    }
    named.update(
        {Path(d).name: d for d in done.directories if Path(d).parent == Path(directory)}
    )
    return named


def unmaterialized(directory: str, done: Completed) -> set[str]:
    """Of the pool in `directory`, its directories of results that the
    build's events give no file of: each an empty tree artifact of no
    solver action, of a stage that requested nothing, which Bazel doesn't
    materialize in the execution root. The planners take them, and the
    comparison compares none of them; a result that one lacks fails the
    Rust planner, which the comparison finds."""
    listed = {str(Path(p).parent) for paths in done.groups.values() for p in paths}
    return {
        d
        for d in done.directories
        if Path(d).parent == Path(directory)
        and Path(d).name.startswith(("results_", "mismatch_results_"))
        and d not in listed
    }


def absent(root: Path, files: Sequence[str], directories: Sequence[str]) -> list[str]:
    """Of `files` and `directories`, paths in the execution root `root`,
    those that aren't there, a file or a directory as each should be, each
    in its words."""
    return [
        f"{path}: no file in the execution root"
        for path in files
        if not (root / path).is_file()
    ] + [
        f"{path}: no directory in the execution root"
        for path in directories
        if not (root / path).is_dir()
    ]


def fields(data: bytes) -> list[tuple[int, bytes]]:
    """The top-level fields of a protobuf message's bytes, each its number
    and its bytes as they are, in their order."""

    def varint(at: int) -> tuple[int, int]:
        shift = value = 0
        while True:
            if at >= len(data):
                raise Refused("a varint past the message's end")
            byte = data[at]
            at += 1
            value |= (byte & 0x7F) << shift
            shift += 7
            if not byte & 0x80:
                return value, at

    found: list[tuple[int, bytes]] = []
    at = 0
    while at < len(data):
        start = at
        key, at = varint(at)
        wire = key & 7
        if wire == 0:
            _, at = varint(at)
        elif wire == 1:
            at += 8
        elif wire == 2:
            size, at = varint(at)
            at += size
        elif wire == 5:
            at += 4
        else:
            raise Refused(f"wire type {wire}")
        if at > len(data):
            raise Refused("a field past the message's end")
        found.append((key >> 3, data[start:at]))
    return found


def identity_apart(data: bytes) -> tuple[list[tuple[int, bytes]], bytes]:
    """A plan's top-level fields but its identity, field 1, each as written,
    and its identity's bytes."""
    given = fields(data)
    identity = [found for number, found in given if number == 1]
    return [found for found in given if found[0] != 1], b"".join(identity)


def plan_difference(ours: bytes, theirs: bytes) -> tuple[str | None, bytes]:
    """How plan `ours` differs from `theirs`, its wire bytes as written but
    its top-level identity, and its identity; None where it doesn't."""
    mine, identity = identity_apart(ours)
    other, _ = identity_apart(theirs)
    if mine == other:
        return None, identity
    first = next((i for i, (a, b) in enumerate(zip(mine, other)) if a != b), None)
    return f"differs at its field {first} ({len(mine)} and {len(other)})", identity


def files(directory: Path) -> set[str]:
    """The files of `directory`, none where it doesn't exist, as an empty
    tree artifact is none."""
    return set(os.listdir(directory)) if directory.is_dir() else set()


def directory_difference(ours: Path, theirs: Path) -> tuple[str | None, int]:
    """How the files of `ours` differ from `theirs`', both directories that
    are there, a file of each name in each, the same bytes; None where they
    don't; and how many it compared, none where they differ."""
    for given in (ours, theirs):
        if not given.is_dir():
            return f"{given} is no directory", 0
    names = files(ours)
    if names != files(theirs):
        return (
            f"files differ: {sorted(names - files(theirs))[:5]} extra, "
            f"{sorted(files(theirs) - names)[:5]} missing",
            0,
        )
    for name in sorted(names):
        if not filecmp.cmp(ours / name, theirs / name, shallow=False):
            return f"{name} differs", 0
    return None, len(names)


def _varint(value: int) -> bytes:
    out = bytearray()
    while value >= 0x80:
        out.append((value & 0x7F) | 0x80)
        value >>= 7
    out.append(value)
    return bytes(out)


def _delimited(number: int, payload: bytes) -> bytes:
    return _varint(number << 3 | 2) + _varint(len(payload)) + payload


def self_checks(plan: bytes, requests: Path, scratch: Path) -> list[str]:
    """The gate's own negative checks, each on a modified copy of what it
    compares or of what a build writes, which must each be found: of the
    plan `plan`, a copy of another identity, the same; one of a field of
    its default value written, one of a byte changed, and one of an
    unknown field, each different; of the directory of requests
    `requests`, which holds a file, a copy without it, with one more, and
    with a byte of it changed, each different, and a copy deleted,
    different both ways, as an empty directory is from one deleted, and
    not there; of a build, a log of one
    LedareSimulate that a cache served, or that ran, refused, one of
    another's not; an option that builds nothing, refused; events of
    another log, of an option that builds nothing, of another nonce, or of
    a target not completed or failed, refused; a pool of a stage or a
    directory missing or extra, refused. What isn't found, each in its
    words."""
    missed: list[str] = []

    def found(check: bool, what: str) -> None:
        if not check:
            missed.append(what)

    given = fields(plan)
    rest = [kept for kept in given if kept[0] != 1]
    reidentified = _delimited(1, b"another") + b"".join(f for _, f in rest)
    found(plan_difference(reidentified, plan)[0] is None, "another identity differs")
    # An invocation of `complete = false` written, which decoding equates to
    # one that omits it.
    explicit = plan + _delimited(2, _delimited(1, b"id") + b"\x18\x00")
    omitted = plan + _delimited(2, _delimited(1, b"id"))
    found(plan_difference(explicit, omitted)[0] is not None, "complete = false written")
    if rest:
        # The last byte of its last field but its identity changed.
        last = max(i for i, (number, _) in enumerate(given) if number != 1)
        number, bytes_of = given[last]
        changed = b"".join(
            bytes_of[:-1] + bytes([bytes_of[-1] ^ 1]) if i == last else written
            for i, (_, written) in enumerate(given)
        )
        found(
            plan_difference(changed, plan)[0] is not None,
            f"a byte of field {number} changed",
        )
    found(plan_difference(plan + b"\x78\x00", plan)[0] is not None, "an unknown field")

    names = sorted(files(requests))

    def removed(copy: Path) -> None:
        (copy / names[0]).unlink()

    def added(copy: Path) -> None:
        (copy / "extra.binpb").write_bytes(b"")

    def flipped(copy: Path) -> None:
        path = copy / names[0]
        data = path.read_bytes() or b"\x00"
        path.write_bytes(bytes([data[0] ^ 1]) + data[1:])

    if names:
        for what, edit in (
            ("a request removed", removed),
            ("a request added", added),
            ("a request's byte changed", flipped),
        ):
            copy = scratch / what.replace(" ", "_").replace("'", "")
            copy.mkdir(parents=True)
            for name in names:
                (copy / name).write_bytes((requests / name).read_bytes())
            edit(copy)
            found(directory_difference(copy, requests)[0] is not None, what)
        found(directory_difference(requests, requests)[0] is None, "a directory itself")
        deleted, empty = scratch / "deleted", scratch / "empty"
        empty.mkdir(parents=True)
        found(
            directory_difference(deleted, requests)[0] is not None
            and directory_difference(requests, deleted)[0] is not None,
            "a request directory deleted",
        )
        found(directory_difference(empty, deleted)[0] is not None, "deleted, not empty")
        found(
            absent(scratch, [], [deleted.name])
            == [f"{deleted.name}: no directory in the execution root"]
            and not absent(scratch, [], [empty.name]),
            "a deleted directory there",
        )
    else:
        missed.append(f"{requests} holds no request to modify")

    spawn = '{"mnemonic": "LedareSimulate", "cacheHit": %s}\n{"mnemonic": "Genrule"}\n'
    found(simulated(spawn % "true") is not None, "a LedareSimulate that a cache served")
    found(simulated(spawn % "false") is not None, "a LedareSimulate that ran")
    found(simulated('{"mnemonic": "Genrule", "cacheHit": true}') is None, "another's")
    for option in ("--nobuild", "--build=false", "--check_up_to_date"):
        found(bool(refused_options([option])), f"the option {option}")
    found(not refused_options(["--jobs=12"]), "an option of the build's own")

    log, events, nonce = Path("/x/log.json"), Path("/x/events.json"), "n"

    def built(options: list[str], nonce: str, success: bool = True) -> Build:
        return Build(
            "i",
            options,
            {"SIGNOFF_EM_COMPARISON": nonce},
            {"//t:p": Completed(success)},
            True,
        )

    own = [f"--execution_log_json_file={log}", f"--build_event_json_file={events}"]
    found(not unbound(built(own, nonce), log, events, nonce), "the build's own events")
    other = [f"--execution_log_json_file={log}.old", own[1]]
    found(bool(unbound(built(other, nonce), log, events, nonce)), "another log")
    found(
        bool(unbound(built([*own, "--nobuild"], nonce), log, events, nonce)),
        "events of --nobuild",
    )
    found(bool(unbound(built(own, "old"), log, events, nonce)), "another nonce")
    found(bool(unbuilt(built(own, nonce), ["//t:q"])), "a target not completed")
    found(bool(unbuilt(built(own, nonce, False), ["//t:p"])), "a target failed")

    pool = "o/p"
    whole = Completed(
        True,
        {
            "gate_artifacts": [f"{pool}/stage_0.binpb", f"{pool}/stage_1.binpb"],
            "planner_artifacts": [
                f"{pool}/stage_0_plan.binpb",
                f"{pool}/stage_1_plan.binpb",
            ],
        },
        [
            f"{pool}/stage_0_plan_requests",
            f"{pool}/stage_1_plan_requests",
            f"{pool}/requests_0",
            f"{pool}/requests_1",
            f"{pool}/mismatch_requests_0",
            f"{pool}/mismatch_requests_1",
            f"{pool}/results_0",
            f"{pool}/mismatch_results_0",
        ],
    )
    found(not unstaged("//t:p", 1, pool, whole), "a pool's own stages")
    for what, done in (
        (
            "a planner's plan missing",
            Completed(
                True,
                {
                    **whole.groups,
                    "planner_artifacts": whole.groups["planner_artifacts"][1:],
                },
                whole.directories,
            ),
        ),
        (
            "a planner's requests missing",
            Completed(True, whole.groups, whole.directories[1:]),
        ),
        (
            "a stage missing",
            Completed(
                True,
                {**whole.groups, "gate_artifacts": whole.groups["gate_artifacts"][:1]},
                whole.directories,
            ),
        ),
        (
            "a stage extra",
            Completed(
                True,
                {
                    **whole.groups,
                    "gate_artifacts": [
                        *whole.groups["gate_artifacts"],
                        f"{pool}/stage_2.binpb",
                    ],
                },
                whole.directories,
            ),
        ),
        ("a directory missing", Completed(True, whole.groups, whole.directories[:-1])),
        (
            "a directory extra",
            Completed(True, whole.groups, [*whole.directories, f"{pool}/results_1"]),
        ),
    ):
        found(bool(unstaged("//t:p", 1, pool, done)), what)
    return missed
