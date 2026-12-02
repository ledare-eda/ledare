# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The cache check of what a block takes of Ledare's estimates
(proposals/symbolic_block_macros.md, "Acceptance"): it builds every action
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
        --mismatch=<pdk>|<estimate> --stress=<pdk>|<estimate> \\
        --planned=<pdk>|<estimate> --unread=<pdk>|<estimate> \\
        [--bazel-flag=<flag> ...] [--log-directory=<path>] [--timeout=<seconds>]

The block's BUILD file names its exceptions file as `exceptions =
"<file>.txtpb"`; `--mismatch`, `--stress` and `--planned` name an estimate
of each kind that the simulations read on a process of the block's, and
`--unread` one of a check's figures that none reads; `--bazel-flag` is
given each build, as `--local_resources=cpu=12`. The steps, in order: a
baseline build; the exceptions file dropped from the BUILD file, then named
again; a decline of the unread estimate, and its reason edited; an override
of the mismatch, its reason edited, and a comment; an override of the
planned estimate, and its value edited; and an override of the stress. Only
the extraction may rerun after an edit of a reason, a comment or what no
simulation reads, and nothing after the file is dropped or named again;
after a value, only the actions of the value's process that read its kind,
and some of them must. The files are restored at the end, whatever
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

# The pool, readings, report, answers and block-under-test targets of a
# block, by the suffix of their names.
_TARGETS = re.compile(r"_(simulations|readings|report|answers|block_under_test)$")

# The extraction's action.
_EXTRACTION = "LedareExceptions"

# The checks that read the electromigration check's pool, whose reports read
# the compiled answers (`_POOL_CHECKS` in ledare/ledare.bzl).
_POOL_CHECKS = (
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


@dataclass(frozen=True)
class Ran:
    """A spawn that the build reran: it ran, or took its outputs from the
    disk or remote cache, `cached`."""

    label: str
    mnemonic: str
    cached: bool


@dataclass(frozen=True)
class Step:
    """An edit and what may and must rerun after it: `allowed`, of the
    targets' names that may rerun, by a regular expression, the extraction
    always may; and `required`, mnemonics of which one must rerun each."""

    name: str
    edit: Callable[[], None]
    allowed: str = r"$^"
    required: tuple[str, ...] = ()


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
        parser.add_argument(flag, required=True, type=_estimate)
    parser.add_argument("--bazel-flag", action="append", default=[])
    parser.add_argument("--log-directory", default="/tmp/estimates_cache_check")
    parser.add_argument("--timeout", type=int, default=7000)
    return parser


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


def _problems(step: Step, ran: Sequence[Ran], block: str) -> list[str]:
    """What is wrong with what reran after `step`."""
    allowed = re.compile(step.allowed)
    problems = [
        f"{spawn.mnemonic} of {spawn.label} reran"
        for spawn in ran
        if spawn.mnemonic != _EXTRACTION
        and not allowed.search(spawn.label.rpartition(":")[2].removeprefix(block))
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
    workspace = Path(os.environ.get("BUILD_WORKSPACE_DIRECTORY", "."))
    package = workspace / args.package
    build = package / "BUILD.bazel"
    original_build = build.read_text()
    named = re.search(r'\n(\s*exceptions = "([^"]+\.txtpb)",\n)', original_build)
    if not named:
        print(f'{build} names no exceptions = "<file>.txtpb"', file=sys.stderr)
        return 2
    exceptions = package / named.group(2)
    original_exceptions = exceptions.read_bytes()
    log_directory = Path(args.log_directory)
    log_directory.mkdir(parents=True, exist_ok=True)

    def append(text: str) -> Callable[[], None]:
        return lambda: exceptions.write_text(exceptions.read_text() + text)

    def replace(old: str, new: str, path: Path = exceptions) -> Callable[[], None]:
        def edit() -> None:
            text = path.read_text()
            if text.count(old) != 1:
                raise ValueError(f"{path} doesn't hold {old!r} once")
            path.write_text(text.replace(old, new))

        return edit

    def entry(kind: str, pdk_estimate: tuple[str, str], more: str, why: str) -> str:
        pdk, estimate = pdk_estimate
        return f'\n{kind} {{\n  pdk: "{pdk}"\n  estimate: "{estimate}"\n{more}  why: "{why}"\n}}\n'

    def of(pdk: str, names: str) -> str:
        return rf"^_{pdk}_({names})$"

    mismatch_pdk = args.mismatch[0]
    planned_pdk = args.planned[0]
    stress_pdk = args.stress[0]
    spec = "simulations|postlayout_simulations|report|postlayout_report|block_under_test|postlayout_block_under_test"
    pool = "|".join(
        [
            "pool_answers",
            "electromigration_answers",
            "electromigration_simulations",
            "hot_carriers_simulations",
            "electromigration_readings",
        ]
        + [check + "_report" for check in _POOL_CHECKS]
    )
    steps = [
        Step("baseline", lambda: None, allowed=r".*"),
        Step("the file dropped", replace(named.group(1), "", build)),
        Step("the file named again", lambda: build.write_text(original_build)),
        Step(
            "a decline of what no simulation reads",
            append(entry("estimate_decline", args.unread, "", "the check's decline")),
        ),
        Step(
            "its reason",
            replace("the check's decline", "the check's decline, reworded"),
        ),
        Step(
            "an override of a mismatch",
            append(
                entry(
                    "estimate_override",
                    args.mismatch,
                    "  value: 2.5\n",
                    "the check's mismatch",
                )
            ),
            allowed=of(
                mismatch_pdk,
                spec + "|symmetry_simulations|symmetry_readings|symmetry_report",
            ),
            required=("LedareBlockUnderTest", "LedareSymmetryReadings"),
        ),
        Step(
            "its reason",
            replace("the check's mismatch", "the check's mismatch, reworded"),
        ),
        Step("a comment", append("\n# The check's comment.\n")),
        Step(
            "an override of a planned estimate",
            append(
                entry(
                    "estimate_override",
                    args.planned,
                    "  value: 0.5\n",
                    "the check's derating",
                )
            ),
            allowed=of(planned_pdk, pool),
            required=("LedareAnswers", "LedarePlan", "LedarePoolReadings"),
        ),
        Step(
            "its value",
            replace(
                '  value: 0.5\n  why: "the check\'s derating"',
                '  value: 0.6\n  why: "the check\'s derating"',
            ),
            allowed=of(planned_pdk, pool),
            required=("LedareAnswers", "LedarePlan", "LedarePoolReadings"),
        ),
        Step(
            "an override of a stress",
            append(
                entry(
                    "estimate_override",
                    args.stress,
                    "  value: 0.5\n",
                    "the check's stress",
                )
            ),
            allowed=of(stress_pdk, spec),
            required=("LedareBlockUnderTest",),
        ),
    ]
    query = subprocess.run(
        ["bazel", "query", f"attr(tags, manual, //{args.package}:*)"],
        cwd=workspace,
        capture_output=True,
        text=True,
        check=True,
    )
    targets = [t for t in query.stdout.split() if _TARGETS.search(t)]
    failed = False
    try:
        for index, step in enumerate(steps):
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
                print(
                    f"{step.name}: the build failed\n{done.stderr[-4000:]}",
                    file=sys.stderr,
                )
                return 1
            ran = _spawns(log)
            problems = _problems(step, ran, args.block)
            failed = failed or bool(problems)
            print(
                f"{step.name}: {len(ran)} reran" + ("" if problems else ", as it may")
            )
            for spawn in ran:
                cached = " (from the disk cache)" if spawn.cached else ""
                print(f"  {spawn.mnemonic} {spawn.label}{cached}")
            for problem in problems:
                print(f"  PROBLEM: {problem}")
    finally:
        build.write_text(original_build)
        exceptions.write_bytes(original_exceptions)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
