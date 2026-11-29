# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Renders the tables of the targets that Bazel target patterns select.

    bazel run //ledare/tables:render -- [<patterns>] --output <dir> [<bazel options>]

Writes, into <dir>, each selected block's and variant's sign-off table, its
qualification table where it has a spec, and any other table that a
project's writer renders, as blocks' areas: every launcher of a writer
(`ledare_table` in ledare/tables/tables.bzl) that the patterns select,
each at its package, so that <dir> mirrors the source tree, as
<dir>/blocks/inverter/inverter_signoff.md. It prints each file that it
wrote, and where. No table is in the source tree, and nothing is a rule to
render: an agent renders when it judges it useful, as before and after a
change, to say what the change moved (decisions/verification.md, "Ledare
renders every block's and variant's sign-off table, ...").

It finds the launchers by their tag, builds them together, so that their
reports, which their writers read, build once and before any table is
written, then runs each launcher directly, without a Bazel invocation per
table. No table is written if a report fails to build; a cached build
writes them all the same. A launcher that fails doesn't stop the others:
the tables that rendered are written and listed, each launcher that failed
is named, and the renderer exits with 1. Only that build's events locate
the launchers; nothing scans an output directory for old reports or
binaries. <dir> is
taken from the directory that `bazel run` started in, and must be new or
empty, so that it holds only what this run rendered.

Patterns select targets; -//... excludes a pattern. With no patterns, or
an exclusion first, start from --default-pattern (//... by default). A
project's binary may set that option to its own blocks' packages. Explicit
patterns replace that default. Other arguments starting with - go to the
build, as --local_resources=cpu=4 does; give their values after '='. Set
BAZEL to choose another Bazel launcher, such as bazelisk.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
from collections.abc import Sequence
from pathlib import Path
from typing import Any
from urllib.parse import unquote, urlparse

# The launchers' tag (`TAG` in tables.bzl).
_TAG = "ledare_table"


def expression(patterns: Sequence[str], *, default_pattern: str = "//...") -> str:
    """The selected patterns in order, starting from the caller's default."""
    if not patterns or patterns[0].startswith("-"):
        patterns = [default_pattern, *patterns]
    selected = patterns[0] + "".join(
        f" - {p[1:]}" if p.startswith("-") else f" + {p}" for p in patterns[1:]
    )
    return f'attr(tags, "\\b{_TAG}\\b", ({selected}))'


def launchers(events: Path, targets: Sequence[str]) -> list[Path]:
    """The selected launchers' exact outputs from this successful build.

    Output groups refer to named file sets, which may themselves refer to
    other sets. Read only each selected target's default group, including
    on cache hits, and refuse incomplete events before writing any table.
    """
    file_sets: dict[str, dict[str, Any]] = {}
    completed: dict[str, dict[str, Any]] = {}
    for line in events.read_text().splitlines():
        if not line.strip():
            continue
        event = json.loads(line)
        id_ = event.get("id", {})
        if "namedSet" in id_:
            file_sets[id_["namedSet"]["id"]] = event["namedSetOfFiles"]
        target = id_.get("targetCompleted", {})
        if target and not target.get("aspect"):
            completed[target["label"]] = event.get("completed", {})

    result = []
    for target in targets:
        built = completed.get(target, {})
        if not built.get("success"):
            raise ValueError(f"{target}: no successful completion in the build events")
        pending = [
            ref["id"]
            for group in built.get("outputGroup", [])
            if group["name"] == "default"
            for ref in group.get("fileSets", [])
        ]
        visited: set[str] = set()
        paths: set[Path] = set()
        while pending:
            id_ = pending.pop()
            if id_ in visited:
                continue
            visited.add(id_)
            files = file_sets.get(id_)
            if files is None:
                raise ValueError(f"{target}: missing output file set {id_}")
            pending.extend(ref["id"] for ref in files.get("fileSets", []))
            for file in files.get("files", []):
                uri = urlparse(file.get("uri", ""))
                if uri.scheme != "file":
                    raise ValueError(f"{target}: launcher is not a local build output")
                paths.add(Path(unquote(uri.path)))
        if len(paths) != 1:
            raise ValueError(f"{target}: expected one launcher, found {len(paths)}")
        path = paths.pop()
        if not path.is_file() or not Path(str(path) + ".runfiles").is_dir():
            raise ValueError(f"{target}: missing launcher or its runfiles: {path}")
        result.append(path)
    return result


def main(argv: Sequence[str]) -> int:
    workspace = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
    if not workspace:
        print("Run the renderer with bazel run.", file=sys.stderr)
        return 2
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--default-pattern", default="//...")
    parser.add_argument("--output", required=True, help="the directory to write into")
    args, remaining = parser.parse_known_args(argv)
    bazel = os.environ.get("BAZEL", "bazel")
    patterns = [a for a in remaining if a.startswith("-//") or not a.startswith("-")]
    options = [a for a in remaining if a.startswith("-") and not a.startswith("-//")]
    output = Path(os.environ.get("BUILD_WORKING_DIRECTORY", workspace), args.output)
    if output.exists() and (not output.is_dir() or any(output.iterdir())):
        print(
            f"{output} isn't a new or empty directory: give one, so that it holds "
            "only the tables that this run renders",
            file=sys.stderr,
        )
        return 2

    def run(*command: str, capture: bool = False) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [bazel, *command],
            cwd=workspace,
            check=True,
            stdout=subprocess.PIPE if capture else None,
            text=True,
        )

    try:
        query = run(
            "query",
            expression(patterns, default_pattern=args.default_pattern),
            capture=True,
        )
        targets = sorted(set((query.stdout or "").split()))
        if not targets:
            print("No table writers found for the selected targets.", file=sys.stderr)
            return 1
        with tempfile.TemporaryDirectory() as directory:
            events = Path(directory, "build_events.json")
            # The launchers run from bazel-bin, so they need the runfiles
            # trees that .bazelrc's --nobuild_runfile_links leaves unbuilt.
            # An option of the configuration: it discards the server's
            # analysis cache, and the next build without it does again.
            run(
                "build",
                *options,
                "--build_runfile_links",
                f"--build_event_json_file={events}",
                *targets,
            )
            found = launchers(events, targets)
        output.mkdir(parents=True, exist_ok=True)
        failed: list[str] = []
        for target, launcher in zip(targets, found, strict=True):
            # A bazel-run parent supplies its own runfiles environment.
            # Each child instead needs the tree built for its launcher.
            env = dict(os.environ)
            for key in (
                "RUNFILES_MANIFEST_FILE",
                "RUNFILES_MANIFEST_ONLY",
                "JAVA_RUNFILES",
                "PYTHON_RUNFILES",
            ):
                env.pop(key, None)
            env["RUNFILES_DIR"] = str(launcher) + ".runfiles"
            try:
                subprocess.run(
                    [str(launcher), str(output)], cwd=workspace, env=env, check=True
                )
            except subprocess.CalledProcessError as error:
                # The others still run, so that one run renders every table
                # that it can and names every writer that fails.
                print(f"{target} failed, exit {error.returncode}", file=sys.stderr)
                failed.append(target)
    except subprocess.CalledProcessError as error:
        print(f"{' '.join(error.cmd)} failed", file=sys.stderr)
        return error.returncode
    except (OSError, ValueError) as error:
        print(error, file=sys.stderr)
        return 1
    written = sorted(path for path in output.rglob("*") if path.is_file())
    for path in written:
        print(path.relative_to(output))
    if failed:
        print(
            f"{len(failed)} of {len(targets)} writers failed, and {len(written)} "
            f"tables were written into {output}: {', '.join(failed)}",
            file=sys.stderr,
        )
        return 1
    if len(written) != len(targets):
        print(
            f"{len(targets)} writers wrote {len(written)} tables into {output}",
            file=sys.stderr,
        )
        return 1
    print(f"Rendered {len(written)} tables into {output}.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
