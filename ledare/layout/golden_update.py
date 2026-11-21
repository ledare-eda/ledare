"""Updates the golden files of what layout code draws, after a change that
is meant to draw something else: finds the tests under //..., or under the
patterns it is given, tagged "layout_golden" with `bazel query`, builds
them all at once, and runs each
with `bazel run <test> -- --update`, which writes its golden file into the
source tree (see "Changing what layout code draws" in
docs/layout.md). `bazel run` refuses a sharded test, and an
update needs every entry, so its commands run with
--test_sharding_strategy=disabled.

Each update appends the path of the file it wrote to a file of the
tool's (`--written`), and the tool ends by formatting exactly those
files, with `bazel run //:format -- <paths>`, into the form they are
checked in, so that a file whose entries didn't change shows no diff. An
update that fails, or that records no file in `--written`, stops the
tool, naming its test, and the tool still formats those written before
it. So a runner of a test tagged "layout_golden" takes golden.py's flags
(`golden.parser()`), `--written` among them, or records the files it
writes as they do.

The build goes on past a test that fails to build (`--keep_going`), as a
block's own golden test does when its layout action can't draw the layout
(decisions/specs.md, "Area, power and delay"): the tool updates every
test that built, then names those that didn't, each with the actions
that failed it and the last line of what they printed, such as the
layout's error, read from the build's events, and exits nonzero.

    bazel run //ledare/layout:golden_update [-- <patterns> <bazel options>]

Target patterns, such as //blocks/strongarm/..., update the golden
tests under them only, and a pattern after `-`, such as
-//blocks/strongarm/..., takes away those under it, in order, as Bazel
reads patterns; one that starts with `-` first takes them away from
//.... The options, such as --local_resources=cpu=4, are passed to the
`bazel build` and `bazel run` commands it runs. Any other argument that
starts with `-` is an option, so an option gives its value after `=`.
It runs the `bazel` on the PATH, or the one $BAZEL names (say, bazelisk).
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from collections.abc import Callable, Iterator, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any
from urllib.parse import unquote, urlparse

# The golden tests under the patterns, or under //... by default.
_QUERY = 'attr(tags, "\\blayout_golden\\b", tests({}))'
_PATTERNS = ["//..."]


def _expression(patterns: Sequence[str]) -> str:
    """The query expression of ``patterns`` in order, a pattern after `-`
    taking away what those before it give."""
    if not patterns or patterns[0].startswith("-"):
        patterns = [*_PATTERNS, *patterns]
    return patterns[0] + "".join(
        f" - {p[1:]}" if p.startswith("-") else f" + {p}" for p in patterns[1:]
    )


# A sharded test runs as one, drawing every entry; given to the build too,
# so that the runs reuse its analysis.
_UNSHARDED = "--test_sharding_strategy=disabled"


@dataclass
class Built:
    """What a build of the golden tests gave, from its events: the tests
    that built, and for each that didn't, why, a line per failed action
    that it depends on."""

    built: set[str] = field(default_factory=set)
    failed: dict[str, list[str]] = field(default_factory=dict)


def _events(path: Path) -> Iterator[dict[str, Any]]:
    if not path.exists():
        return
    for line in path.read_text().splitlines():
        if line.strip():
            yield json.loads(line)


def _last_line(uri: str) -> str:
    """The last line that isn't blank of the file at `uri`, or ""."""
    path = Path(unquote(urlparse(uri).path)) if uri.startswith("file:") else None
    if path is None or not path.exists():
        return ""
    lines = path.read_text(errors="replace").splitlines()
    return next((line.strip() for line in reversed(lines) if line.strip()), "")


def built(path: Path, targets: Sequence[str]) -> Built:
    """Which of `targets` the build whose events (`--build_event_json_file`)
    are at `path` built, and why each of the others didn't: each failed
    action that its completion names as a cause, by its target and
    mnemonic, with the last line of its stderr (the layout's error, for a
    layout action), or Bazel's message for it."""
    actions: dict[str, str] = {}
    causes: dict[str, list[str]] = {}
    result = Built()
    for event in _events(path):
        id_ = event.get("id", {})
        if "actionCompleted" in id_ and "action" in event:
            action = event["action"]
            why = (
                _last_line(action.get("stderr", {}).get("uri", ""))
                or (
                    action.get("failureDetail", {}).get("message", "").splitlines()
                    or [""]
                )[0]
            )
            actions[json.dumps(id_, sort_keys=True)] = (
                f"{action.get('label', '?')} ({action.get('type', 'an action')}) "
                f"failed: {why}"
            )
        completed = id_.get("targetCompleted")
        if completed is None or "aspect" in completed:
            continue
        label = completed.get("label", "")
        if event.get("completed", {}).get("success"):
            result.built.add(label)
            continue
        causes[label] = [
            json.dumps(child, sort_keys=True)
            for child in event.get("children", [])
            if "actionCompleted" in child
        ]
    for target in targets:
        if target not in result.built:
            found = [actions[c] for c in causes.get(target, []) if c in actions]
            result.failed[target] = found or [
                "failed to build: see the build's output above"
            ]
    return result


def main(argv: Sequence[str]) -> int:
    workspace = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
    if not workspace:
        print("Run it with bazel run, which says where the source tree is.")
        return 2
    bazel = os.environ.get("BAZEL", "bazel")
    patterns = [a for a in argv if a.startswith("-//") or not a.startswith("-")]
    options = [a for a in argv if a.startswith("-") and not a.startswith("-//")]

    def run(
        *command: str, capture: bool = False, check: bool = True
    ) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [bazel, *command],
            cwd=workspace,
            check=check,
            stdout=subprocess.PIPE if capture else None,
            text=True,
        )

    try:
        expression = _expression(patterns)
        query = run("query", _QUERY.format(expression), capture=True)
        targets = (query.stdout or "").split()
        if not targets:
            print(f"No golden tests found under {expression}.")
            return 1
        # Build them all at once, past those that fail to build, then
        # update one after the other those that built.
        with tempfile.TemporaryDirectory() as directory:
            events = Path(directory, "build_events.json")
            build = [
                "build",
                "--keep_going",
                f"--build_event_json_file={events}",
                _UNSHARDED,
                *options,
                *targets,
            ]
            status = run(*build, check=False).returncode
            result = built(events, targets)
        if status and not result.built:
            print(f"{' '.join([bazel, *build])} failed")
            for target, why in result.failed.items():
                print(f"  {target}: {'; '.join(why)}")
            return status
        updated = [t for t in targets if t in result.built]
        with tempfile.TemporaryDirectory() as directory:
            written = Path(directory, "written")
            try:
                for target in updated:
                    recorded = len(_lines(written))
                    try:
                        run(
                            "run",
                            _UNSHARDED,
                            *options,
                            target,
                            "--",
                            "--update",
                            f"--written={written}",
                        )
                    except subprocess.CalledProcessError:
                        print(_REFUSED.format(target))
                        raise
                    if len(_lines(written)) == recorded:
                        print(f"{target} recorded no file it wrote in --written:")
                        print(_RUNNER)
                        return 1
            finally:
                _format(run, _UNSHARDED, *options, paths=_written(written))
    except subprocess.CalledProcessError as error:
        print(f"{' '.join(error.cmd)} failed")
        return error.returncode
    print(f"Updated the golden files of {_tests(len(updated))}:")
    for target in updated:
        print(f"  {target}")
    if not result.failed:
        return 0
    print(
        f"Didn't update the golden files of {_tests(len(result.failed))}, which "
        "failed to build:"
    )
    for target, why in result.failed.items():
        print(f"  {target}:")
        for line in why:
            print(f"    {line}")
    return status or 1


# What a test's runner needs, for golden_update to know what it wrote.
_RUNNER = (
    "  a golden test's runner takes golden.py's flags (golden.parser()),\n"
    "  and with --update --written=<file> appends each path it writes to it"
)

# Said of a test whose update failed, which may be its runner refusing
# --written ("unrecognized arguments").
_REFUSED = (
    "{} failed to update. If it refused --written (unrecognized arguments):\n" + _RUNNER
)


def _lines(path: Path) -> list[str]:
    """The lines of the file at `path` that aren't blank; none if there is
    no file."""
    if not path.exists():
        return []
    return [line for line in path.read_text().splitlines() if line]


def _written(path: Path) -> list[str]:
    """The paths, a line each, that the updates appended to the file at
    `path`, once each, in order."""
    return list(dict.fromkeys(_lines(path)))


def _format(
    run: Callable[..., subprocess.CompletedProcess[str]],
    *options: str,
    paths: Sequence[str],
) -> None:
    """Formats `paths`, the files that the updates wrote, and says so."""
    if not paths:
        return
    run("run", *options, "//:format", "--", *paths)
    print(f"Formatted {_files(len(paths))}:")
    for path in paths:
        print(f"  {path}")


def _files(count: int) -> str:
    return f"{count} file{'' if count == 1 else 's'}"


def _tests(count: int) -> str:
    return f"{count} test{'' if count == 1 else 's'}"


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
