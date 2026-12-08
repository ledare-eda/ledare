# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The cache check of what a block takes of the PDK package's estimates
(proposals/done/symbolic_block_macros.md, "Acceptance"): it builds every action
of a block that reads its exceptions' extraction's files of estimates or its
compiled answers files, edits the block's exceptions file and its BUILD
file one step at a time, rebuilds, and holds what reran after each edit to
what may and must rerun, from Bazel's execution log. An action reruns where
its inputs changed since the last build, as its action cache entry no longer
holds: it runs, or takes its outputs from the disk cache where an earlier
build ran it on the same inputs, and the log holds both, and no action whose
action cache entry held.

    bazel run //tools/estimates_cache:estimates_cache_check -- \\
        --package=<package> --block=<name> \\
        [--mismatch=<pdk>|<estimate>] [--stress=<pdk>|<estimate>] \\
        [--planned=<pdk>|<estimate>] [--unread=<pdk>|<estimate>] \\
        [--bazel-flag=<flag> ...] [--log-directory=<path>] [--timeout=<seconds>]

`--block` is a block or a variant of `--package`, whose call in the
package's BUILD file, the one whose `name` it is, names its exceptions file
as `exceptions = "<file>.txtpb"`; the check edits that line and that file
alone, and builds the block's own pool, readings, report, sign-off
reports, answers and block-under-test targets, `<block>_...`, but those of
another block whose name starts with `<block>_`. `--mismatch`, `--stress` and `--planned` name
an estimate of each kind that the simulations read on a process of the
block's, and `--unread` one of a check's figures that none reads, which the
block neither declines nor overrides yet; each kind's steps run where its
flag is given, and at least one must be. `--bazel-flag` is given each build,
as `--local_resources=cpu=12`.

The steps, in order: a baseline build; the exceptions file dropped from the
BUILD file, then named again, where the block takes nothing of the estimates
that an action reads, as its extraction's files of them are then empty; a
decline of the unread estimate, and its reason edited; an override of the
mismatch, and its reason edited; a comment; an override of the planned
estimate, and its value edited; and an override of the stress. Only the
extraction may rerun after an edit of a reason, a comment or what no
simulation reads, and nothing after the file is dropped or named again;
after a value, only the block's actions of the value's process that read its
kind, and some of them must. The files are restored at the end, whatever
happened. It runs Bazel in the workspace that `bazel run` started in, one
build at a time, so run nothing else in that output base meanwhile.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from pathlib import Path

# The pool, readings, report, sign-off reports, answers and block-under-test
# targets of a block, by the suffix of their names.
_TARGETS = re.compile(
    r"_(simulations|readings|report|signoff_reports|answers|block_under_test)$"
)

# A block's sign-off reports on a PDK, whose runs are its DRC, its sign-off
# checks and the checks that read the electromigration check's pool
# (`signoff_reports` in ledare/signoff_reports.bzl), by the suffix of its
# name.
_REPORTS = "_signoff_reports"

# The suffix of a block's or a variant's exceptions' extraction, which every
# one has, by which the check knows the names of a package's blocks.
_EXTRACT = "_exceptions_extract"

# The extraction's action.
_EXTRACTION = "LedareExceptions"

# A call of a BUILD file, from its name's line to its closing parenthesis,
# each at the line's start, as buildifier formats one.
_CALL = re.compile(r"^\w+\(\n.*?^\)\n", re.MULTILINE | re.DOTALL)

# A call's line that names its exceptions file of the package.
_EXCEPTIONS = re.compile(r'^    exceptions = "([^"]+\.txtpb)",\n', re.MULTILINE)

# The mnemonics of the checks that read the electromigration check's pool,
# whose reports read the compiled answers (`_POOL_CHECKS` in
# ledare/ledare.bzl, ledare/toolbox/signoff/tools.bzl), and of the
# electromigration check's answers and its configuration, which its filler
# writes of the block's planned estimates (`--taken-estimates`, of
# `<block>_exceptions_extract/<pdk>/planned_estimates.binpb`), each a run of
# the block's sign-off reports, which are DRC's and the sign-off checks' runs
# too. Only a planned estimate's steps allow them (a comment's and a reason's
# edits change no planned value).
_POOL_MNEMONICS = (
    "LedarePoolAnswers",
    "LedareDiodeBiasReport",
    "LedareElectromigrationConfig",
    "LedareElectromigrationReport",
    "LedareHighVoltageWellsReport",
    "LedareHotCarriersReport",
    "LedareNarrowPolyReport",
    "LedarePolyCurrentsReport",
    "LedarePreferredResistorCurrentsReport",
    "LedareResistorCurrentsReport",
    "LedareVoltagesReport",
)

# A spec check's targets, of the block under test, its pool (each stage's
# round `<pool>_plan_<stage>` and the pool itself) and its report, before and
# after layout.
_SPEC = (
    r"simulations(_plan_\d+)?|postlayout_simulations(_plan_\d+)?"
    r"|report|postlayout_report|block_under_test|postlayout_block_under_test"
)

# The symmetry check's targets, which read a mismatch too.
_SYMMETRY = r"symmetry_simulations(_plan_\d+)?|symmetry_readings|symmetry_report"

# The targets that read the compiled answers, which hold the planned
# estimates: the pool's programs' answers, the pools (each stage's round and
# the pool itself) and their readings, and the sign-off reports, whose runs of
# the checks that read the pool and the electromigration check's answers alone
# may rerun (`_POOL_MNEMONICS`).
_POOL = "|".join(
    [
        "pool_answers",
        r"electromigration_simulations(_plan_\d+)?",
        r"hot_carriers_simulations(_plan_\d+)?",
        "electromigration_readings",
        "signoff_reports",
    ]
)


@dataclass(frozen=True)
class Ran:
    """A spawn that the build reran: it ran, or took its outputs from the
    disk or remote cache, `cached`."""

    label: str
    mnemonic: str
    cached: bool


@dataclass(frozen=True)
class Step:
    """An edit and what may and must rerun after it: `allowed`, by a
    regular expression, of the block's targets' names after `<block>`, and
    of another's labels, the extraction always may; `reports`, the
    mnemonics of the runs of the block's sign-off reports that may rerun
    where `allowed` allows them, or None for any; and `required`, mnemonics
    of which one must rerun each."""

    name: str
    edit: Callable[[], None]
    allowed: str = r"$^"
    reports: tuple[str, ...] | None = None
    required: tuple[str, ...] = ()


@dataclass(frozen=True)
class Named:
    """The line of a BUILD file that names a block's exceptions file, by its
    span in the file's text, and the file, by its path in the package."""

    start: int
    end: int
    file: str


def _estimate(value: str) -> tuple[str, str]:
    pdk, separator, estimate = value.partition("|")
    if not separator or not pdk or not estimate:
        raise argparse.ArgumentTypeError(f"{value} isn't <pdk>|<estimate>")
    return pdk, estimate


def _parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--package", required=True)
    parser.add_argument("--block", required=True)
    for flag in ("--mismatch", "--stress", "--planned", "--unread"):
        parser.add_argument(flag, type=_estimate)
    parser.add_argument("--bazel-flag", action="append", default=[])
    parser.add_argument("--log-directory", default="/tmp/estimates_cache_check")
    parser.add_argument("--timeout", type=int, default=7000)
    return parser


def _named(text: str, block: str) -> Named:
    """Where `text`, a BUILD file, names `block`'s exceptions file: the line
    of the one call whose `name` is `block`."""
    name = re.compile(rf'^    name = "{re.escape(block)}",$', re.MULTILINE)
    calls = [call for call in _CALL.finditer(text) if name.search(call.group(0))]
    if len(calls) != 1:
        raise ValueError(f"{len(calls)} calls, not one, are named {block!r}")
    call = calls[0]
    lines = list(_EXCEPTIONS.finditer(call.group(0)))
    if len(lines) != 1:
        raise ValueError(f'{block} names no exceptions = "<file>.txtpb" once')
    line = lines[0]
    return Named(call.start() + line.start(), call.start() + line.end(), line.group(1))


def _own(names: Sequence[str], block: str) -> list[str]:
    """Of a package's target names, `block`'s own that the check builds:
    `<block>_...`, but another block's whose name starts with `<block>_`."""
    blocks = {name.removesuffix(_EXTRACT) for name in names if name.endswith(_EXTRACT)}
    if block not in blocks:
        raise ValueError(f"the package has no block or variant {block!r}")
    others = [other + "_" for other in blocks if other.startswith(block + "_")]
    return sorted(
        name
        for name in names
        if name.startswith(block + "_")
        and not any(name.startswith(other) for other in others)
        and _TARGETS.search(name)
    )


def _query(workspace: Path, expression: str) -> list[str]:
    """The names of the targets that `expression` finds."""
    found = subprocess.run(
        ["bazel", "query", expression],
        cwd=workspace,
        capture_output=True,
        text=True,
        check=True,
    )
    return [label.rpartition(":")[2] for label in found.stdout.split()]


def _takes_nothing(workspace: Path, package: str, block: str) -> bool:
    """Whether the block's extraction's files of what it takes of each kind
    of estimate, as the last build wrote them, are each empty: the build
    names the extraction, so that they are in bazel-bin, as Bazel fetches
    only the outputs of the targets that it names from the disk cache."""
    extraction = workspace / "bazel-bin" / package / (block + _EXTRACT)
    files = sorted(extraction.glob("*/*_estimates.binpb"))
    return bool(files) and all(file.stat().st_size == 0 for file in files)


def _spawns(log: Path) -> list[Ran]:
    """The spawns of an execution log in JSON, `--execution_log_json_file`,
    each of which the build reran."""
    text = log.read_text()
    decoder = json.JSONDecoder()
    found: list[Ran] = []
    at = 0
    while True:
        while at < len(text) and text[at].isspace():
            at += 1
        if at >= len(text):
            return found
        spawn, at = decoder.raw_decode(text, at)
        cached = bool(
            spawn.get("cacheHit")
            or spawn.get("remoteCacheHit")
            or "cache hit" in spawn.get("runner", "")
        )
        found.append(
            Ran(spawn.get("targetLabel", ""), spawn.get("mnemonic", ""), cached)
        )


def _problems(step: Step, ran: Sequence[Ran], package: str, block: str) -> list[str]:
    """What is wrong with what reran after `step`: an action of another
    target than the block's, or of one of its own that `step` doesn't
    allow, but the extraction, or of its sign-off reports one of another
    mnemonic than `step.reports` names, where it names any; or none of a
    mnemonic that it requires."""
    allowed = re.compile(step.allowed)
    own = f"//{package}:{block}"
    problems = [
        f"{spawn.mnemonic} of {spawn.label} reran"
        for spawn in ran
        if spawn.mnemonic != _EXTRACTION
        and (
            not allowed.search(
                spawn.label.removeprefix(own)
                if spawn.label.startswith(own)
                else spawn.label
            )
            or (
                step.reports is not None
                and spawn.label.startswith(own)
                and spawn.label.endswith(_REPORTS)
                and spawn.mnemonic not in step.reports
            )
        )
    ]
    mnemonics = {spawn.mnemonic for spawn in ran}
    problems += [
        f"no {mnemonic} reran"
        for mnemonic in step.required
        if mnemonic not in mnemonics
    ]
    return problems


def main(argv: Sequence[str]) -> int:
    args = _parser().parse_args(argv)
    if not (args.mismatch or args.stress or args.planned or args.unread):
        print(
            "give at least one of --mismatch, --stress, --planned and --unread",
            file=sys.stderr,
        )
        return 2
    workspace = Path(os.environ.get("BUILD_WORKSPACE_DIRECTORY", "."))
    package = workspace / args.package
    build = package / "BUILD.bazel"
    original_build = build.read_text()
    try:
        named = _named(original_build, args.block)
        manual = set(_query(workspace, f"attr(tags, manual, //{args.package}:*)"))
        # The block's own targets, the manual ones and its sign-off
        # reports, which a wildcard builds, and its extraction, whose files
        # of estimates `_takes_nothing` reads.
        targets = [
            f"//{args.package}:{name}"
            for name in _own(_query(workspace, f"//{args.package}:*"), args.block)
            if name in manual or name.endswith(_REPORTS)
        ] + [f"//{args.package}:{args.block}{_EXTRACT}"]
    except ValueError as error:
        print(f"{build}: {error}", file=sys.stderr)
        return 2
    exceptions = package / named.file
    original_exceptions = exceptions.read_bytes()
    log_directory = Path(args.log_directory)
    log_directory.mkdir(parents=True, exist_ok=True)

    def append(text: str) -> Callable[[], None]:
        return lambda: exceptions.write_text(exceptions.read_text() + text)

    def replace(old: str, new: str) -> Callable[[], None]:
        def edit() -> None:
            text = exceptions.read_text()
            if text.count(old) != 1:
                raise ValueError(f"{exceptions} doesn't hold {old!r} once")
            exceptions.write_text(text.replace(old, new))

        return edit

    def drop() -> None:
        build.write_text(original_build[: named.start] + original_build[named.end :])

    def entry(kind: str, pdk_estimate: tuple[str, str], more: str, why: str) -> str:
        pdk, estimate = pdk_estimate
        return f'\n{kind} {{\n  pdk: "{pdk}"\n  estimate: "{estimate}"\n{more}  why: "{why}"\n}}\n'

    def override(
        pdk_estimate: tuple[str, str], value: str, why: str
    ) -> Callable[[], None]:
        return append(
            entry("estimate_override", pdk_estimate, f"  value: {value}\n", why)
        )

    def of(pdk: str, names: str) -> str:
        return rf"^_{pdk}_({names})$"

    def rebuild(index: int, step: Step) -> bool:
        """Edits, builds, and prints what reran; whether all is well."""
        step.edit()
        log = log_directory / f"{index}.json"
        done = subprocess.run(
            [
                "timeout",
                "-k",
                "60",
                "-s",
                "INT",
                str(args.timeout),
                "bazel",
                "build",
                *args.bazel_flag,
                f"--execution_log_json_file={log}",
                *targets,
            ],
            cwd=workspace,
            capture_output=True,
            text=True,
        )
        if done.returncode != 0:
            raise RuntimeError(f"{step.name}: the build failed\n{done.stderr[-4000:]}")
        ran = _spawns(log)
        problems = _problems(step, ran, args.package, args.block)
        print(f"{step.name}: {len(ran)} reran" + ("" if problems else ", as it may"))
        for spawn in ran:
            cached = " (from the disk cache)" if spawn.cached else ""
            print(f"  {spawn.mnemonic} {spawn.label}{cached}")
        for problem in problems:
            print(f"  PROBLEM: {problem}")
        return not problems

    steps: list[Step] = []
    if args.unread:
        steps += [
            Step(
                "a decline of what no simulation reads",
                append(
                    entry("estimate_decline", args.unread, "", "the check's decline")
                ),
            ),
            Step(
                "its reason",
                replace("the check's decline", "the check's decline, reworded"),
            ),
        ]
    if args.mismatch:
        steps += [
            Step(
                "an override of a mismatch",
                override(args.mismatch, "2.5", "the check's mismatch"),
                allowed=of(args.mismatch[0], _SPEC + "|" + _SYMMETRY),
                required=(
                    "LedareBlockUnderTest",
                    "LedareCompile",
                    "LedareSymmetryReadings",
                ),
            ),
            Step(
                "its reason",
                replace("the check's mismatch", "the check's mismatch, reworded"),
            ),
        ]
    steps.append(Step("a comment", append("\n# The check's comment.\n")))
    if args.planned:
        pool = of(args.planned[0], _POOL)
        planning = ("LedarePoolAnswers", "LedarePlan", "LedarePoolReadings")
        steps += [
            Step(
                "an override of a planned estimate",
                override(args.planned, "0.5", "the check's derating"),
                allowed=pool,
                reports=_POOL_MNEMONICS,
                required=planning,
            ),
            Step(
                "its value",
                replace(
                    '  value: 0.5\n  why: "the check\'s derating"',
                    '  value: 0.6\n  why: "the check\'s derating"',
                ),
                allowed=pool,
                reports=_POOL_MNEMONICS,
                required=planning,
            ),
        ]
    if args.stress:
        steps.append(
            Step(
                "an override of a stress",
                override(args.stress, "0.5", "the check's stress"),
                allowed=of(args.stress[0], _SPEC),
                required=("LedareBlockUnderTest", "LedareCompile"),
            )
        )
    print(f"{len(targets)} targets of {args.block}")
    well = True
    try:
        well = rebuild(0, Step("baseline", lambda: None, allowed=r".*"))
        if _takes_nothing(workspace, args.package, args.block):
            steps[:0] = [
                Step("the file dropped", drop),
                Step("the file named again", lambda: build.write_text(original_build)),
            ]
        else:
            print(
                "the file isn't dropped: the block takes estimates that its actions read"
            )
        for index, step in enumerate(steps, start=1):
            well = rebuild(index, step) and well
    except (RuntimeError, ValueError) as error:
        print(error, file=sys.stderr)
        well = False
    finally:
        build.write_text(original_build)
        exceptions.write_bytes(original_exceptions)
    return 0 if well else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
