"""Command line for the configured geometric decks."""

from __future__ import annotations

import argparse
import os
import shutil
import sys
import tempfile
from collections.abc import Sequence
from pathlib import Path

from ic.drc import runner
from ic.drc.resources import Resources, configuration


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pdk", required=True, choices=("sky130A", "gf180mcuD"))
    parser.add_argument("--gds", required=True, type=Path)
    parser.add_argument("--top", required=True)
    parser.add_argument("--report", required=True, type=Path)
    parser.add_argument(
        "--decks",
        choices=("all", "rules", "guidelines"),
        default="all",
        help="run all configured decks, only rule decks, or only guidelines",
    )
    parser.add_argument(
        "--files", type=Path, help="directory for native KLayout reports"
    )
    args = parser.parse_args(argv)
    # bazel run starts in runfiles; CLI paths are relative to the caller.
    caller = Path(os.environ.get("BUILD_WORKING_DIRECTORY", Path.cwd()))
    gds = caller / args.gds
    output = caller / args.report
    if gds.resolve() == output.resolve():
        print("the report must not overwrite the input GDS", file=sys.stderr)
        return 2
    # A failed invocation must not leave an earlier report looking current.
    output.unlink(missing_ok=True)
    files = caller / args.files if args.files is not None else None
    if files is not None:
        # This directory holds native reports from the last successful run.
        # Remove them before starting, including if this run then fails.
        for stale in files.glob("*.lyrdb"):
            stale.unlink()
    with tempfile.TemporaryDirectory(prefix="drc-") as directory:
        work = Path(directory)
        try:
            config = configuration(args.pdk)
            if args.decks != "all":
                selected = [
                    deck
                    for deck in config.decks
                    if (deck.id == "guidelines") == (args.decks == "guidelines")
                ]
                if not selected:
                    raise ValueError(f"{args.pdk} has no {args.decks} deck")
                config.ClearField("decks")
                config.decks.extend(selected)
            report = runner.check(
                config,
                gds,
                args.top,
                work,
                Resources.for_pdk(args.pdk),
            )
        except (runner.ToolError, ValueError, OSError) as error:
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
