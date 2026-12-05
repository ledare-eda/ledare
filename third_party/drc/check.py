# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Command line for the configured geometric decks."""

from __future__ import annotations

import argparse
import os
import shutil
import sys
import tempfile
from collections.abc import Sequence
from pathlib import Path

from google.protobuf.message import DecodeError

from third_party.drc import runner
from third_party.drc.resources import Resources, load_configuration


def _top(gds: Path) -> str:
    """The one top cell of `gds`, where the caller names none: a caller that
    makes the GDS by a build action can't name a top that the action names.
    Raises ValueError where it has none or several, as the decks check a GDS
    of one top cell, whichever the caller names (`runner.check`)."""
    tops = runner.top_cells(gds)
    if not tops:
        raise ValueError(f"{gds} has no top cell: the decks check a GDS of one")
    if len(tops) > 1:
        raise ValueError(
            f"{gds} has {len(tops)} top cells, {', '.join(sorted(tops))}: "
            "the decks check a GDS of one"
        )
    return tops[0]


def _caller_path(caller: Path, path: Path) -> Path:
    """Resolve `path` relative to `caller` without following symlinks."""
    return Path(os.path.abspath(caller / path))


def _same_path(first: Path, second: Path) -> bool:
    """Whether `first` and `second` refer to the same file, including links."""
    if first.resolve() == second.resolve():
        return True
    if first.exists() and second.exists():
        try:
            return os.path.samefile(first, second)
        except OSError:
            return False
    return False


def _outputs_on_inputs(
    output: Path, files: Path | None, inputs: Sequence[tuple[str, Path]]
) -> str | None:
    """Why the report or a native report in `files`, which the run removes
    before it starts, is one of its direct `inputs`, or None."""
    for label, candidate in inputs:
        if _same_path(output, candidate):
            return f"the report must not overwrite {label}: {candidate}"
    if files is not None:
        for stale in files.glob("*.lyrdb"):
            for label, candidate in inputs:
                if _same_path(stale, candidate):
                    return (
                        f"--files holds {label}, {candidate}, among the native "
                        "reports that the run removes"
                    )
    return None


def _remove_previous(output: Path, files: Path | None) -> None:
    """Removes the last run's report and native reports, so that a failed
    invocation doesn't leave an earlier report looking current."""
    output.unlink(missing_ok=True)
    if files is not None:
        for stale in files.glob("*.lyrdb"):
            stale.unlink()


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--config",
        required=True,
        type=Path,
        help="compiled drc.Decks binary proto naming the PDK and its decks",
    )
    parser.add_argument(
        "--output-kinds",
        type=Path,
        help="compiled drc.OutputKinds binary proto classifying deck outputs",
    )
    parser.add_argument(
        "--pdk-root",
        type=Path,
        help="directory holding the PDK files named by configured decks",
    )
    parser.add_argument(
        "--package-root",
        type=Path,
        help="directory holding package-owned decks named by package_deck",
    )
    parser.add_argument("--gds", required=True, type=Path)
    parser.add_argument(
        "--top", help="the cell to check; by default, the GDS's one top cell"
    )
    parser.add_argument(
        "--report",
        required=True,
        type=Path,
        help="the report to write; removed before the run, so not a deck or a "
        "file a deck reads",
    )
    parser.add_argument(
        "--decks",
        choices=("all", "rules", "guidelines"),
        default="all",
        help="run all configured decks, only rule decks, or only guidelines",
    )
    parser.add_argument(
        "--files",
        type=Path,
        help="directory for native KLayout reports, whose *.lyrdb are removed "
        "before the run",
    )
    args = parser.parse_args(argv)
    # bazel run starts in runfiles; CLI paths are relative to the caller.
    caller = Path(os.environ.get("BUILD_WORKING_DIRECTORY", Path.cwd()))
    config_path = _caller_path(caller, args.config)
    output_kinds = (
        _caller_path(caller, args.output_kinds)
        if args.output_kinds is not None
        else None
    )
    pdk_root = (
        _caller_path(caller, args.pdk_root) if args.pdk_root is not None else None
    )
    package_root = (
        _caller_path(caller, args.package_root)
        if args.package_root is not None
        else None
    )
    gds = caller / args.gds
    output = caller / args.report
    files = caller / args.files if args.files is not None else None
    # The run removes its outputs, the report and the native reports in
    # `--files`, before anything that can fail, so that a failed run leaves no
    # earlier report looking current. It refuses outputs that are its direct
    # inputs. The decks and the files they read are the caller's to keep apart
    # from its outputs, as a build action's declared paths are.
    direct_inputs: list[tuple[str, Path]] = [
        ("the input GDS", gds),
        ("--config", config_path),
    ]
    if output_kinds is not None:
        direct_inputs.append(("--output-kinds", output_kinds))
    if refusal := _outputs_on_inputs(output, files, direct_inputs):
        print(refusal, file=sys.stderr)
        return 2
    _remove_previous(output, files)
    try:
        config = load_configuration(config_path)
    except (DecodeError, ValueError, OSError) as error:
        print(error, file=sys.stderr)
        return 2
    with tempfile.TemporaryDirectory(prefix="drc-") as directory:
        work = Path(directory)
        try:
            if args.decks != "all":
                selected = [
                    deck
                    for deck in config.decks
                    if (deck.id == "guidelines") == (args.decks == "guidelines")
                ]
                if not selected:
                    raise ValueError(f"{config.pdk} has no {args.decks} deck")
                config.ClearField("decks")
                config.decks.extend(selected)
            top = args.top if args.top is not None else _top(gds)
            report = runner.check(
                config,
                gds,
                top,
                work,
                Resources.pinned(
                    pdk_root,
                    package_root=package_root,
                    output_kinds=output_kinds,
                ),
            )
        except (runner.ToolError, DecodeError, ValueError, OSError) as error:
            for log in sorted(work.rglob("*.log")):
                sys.stderr.write(log.read_text())
            print(error, file=sys.stderr)
            return 2
        if files is not None:
            files.mkdir(parents=True, exist_ok=True)
            for native in work.glob("*/drc.lyrdb"):
                shutil.copyfile(native, files / (native.parent.name + ".lyrdb"))
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_bytes(report.SerializeToString(deterministic=True))
    print(
        f"{report.cell} on {report.pdk}: {report.violations} rule violations, "
        f"{report.guideline_findings} guideline findings"
    )
    # A build action succeeds on violations, whose report its test reads.
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
