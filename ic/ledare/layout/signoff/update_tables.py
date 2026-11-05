"""Update report-backed sign-off tables selected by Bazel target patterns.

    bazel run //ic/ledare/layout/signoff:update_tables -- <patterns> <bazel options>

Find batch launchers by the tag that ledare_block and ledare_variant give
them. Build them together so shared report actions run once, then run the
launchers directly with --update. They preserve the writers' default
arguments and report runfiles, without a Bazel invocation per table. No
table is updated if building their reports fails; a cached build still
writes the tables into this checkout. Only that build's events locate the
launchers; nothing scans an output directory for old reports or binaries.

Patterns select targets; -//... excludes a pattern. With no patterns, or
an exclusion first, start from --default-pattern (//... by default). A
project's binary may set that option to its own blocks' package. Explicit
patterns replace that default. Other arguments starting with - go to the
build, as --local_resources=cpu=4 does; give their values after '='.
Use bazel run so BUILD_WORKSPACE_DIRECTORY names the source tree, and set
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

_TAG = "ledare_signoff_table_update"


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
    on cache hits, and refuse incomplete events before updating any table.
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
        print("Run this updater with bazel run.", file=sys.stderr)
        return 2
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--default-pattern", default="//...")
    args, remaining = parser.parse_known_args(argv)
    bazel = os.environ.get("BAZEL", "bazel")
    patterns = [a for a in remaining if a.startswith("-//") or not a.startswith("-")]
    options = [a for a in remaining if a.startswith("-") and not a.startswith("-//")]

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
            print(
                "No sign-off table writers found for the selected blocks.",
                file=sys.stderr,
            )
            return 1
        with tempfile.TemporaryDirectory() as directory:
            events = Path(directory, "build_events.json")
            # The writers run from bazel-bin, so they need the runfiles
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
            writers = launchers(events, targets)
        for writer in writers:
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
            env["RUNFILES_DIR"] = str(writer) + ".runfiles"
            subprocess.run(
                [str(writer), "--update"], cwd=workspace, env=env, check=True
            )
    except subprocess.CalledProcessError as error:
        print(f"{' '.join(error.cmd)} failed", file=sys.stderr)
        return error.returncode
    except (OSError, ValueError) as error:
        print(error, file=sys.stderr)
        return 1
    print(f"Updated {len(targets)} sign-off tables.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
