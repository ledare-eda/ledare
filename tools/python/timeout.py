"""Run a hermetic action tool with a deadline, including its subprocesses."""

from __future__ import annotations

import argparse
import math
import os
import signal
import subprocess
import sys
import tempfile
import time
from collections.abc import Sequence
from pathlib import Path
from types import FrameType

from tools.python import phases


def run(command: Sequence[str], seconds: float) -> int:
    """Wait without doing CPU work; kill the tool's process group on timeout."""
    if not math.isfinite(seconds) or seconds <= 0 or not command:
        raise ValueError("a timeout needs a command and positive seconds")
    # A Bazel executable locates its own runfiles. The launcher's runfiles
    # environment would otherwise redirect a child Python executable into
    # this tool's much smaller tree.
    environment = dict(os.environ)
    for name in (
        "RUNFILES_DIR",
        "RUNFILES_MANIFEST_FILE",
        "RUNFILES_MANIFEST_ONLY",
        "TEST_SRCDIR",
        "JAVA_RUNFILES",
    ):
        environment.pop(name, None)
    # Where the tool records its phases (phases.py), which a timeout reports.
    with tempfile.TemporaryDirectory() as directory:
        recorded = Path(directory) / "phases"
        environment[phases.ENVIRONMENT] = str(recorded)
        return _run(command, seconds, environment, recorded)


def _run(
    command: Sequence[str],
    seconds: float,
    environment: dict[str, str],
    recorded: Path,
) -> int:
    with subprocess.Popen(command, start_new_session=True, env=environment) as process:

        def kill() -> None:
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass

        def interrupted(number: int, _frame: FrameType | None) -> None:
            kill()
            raise SystemExit(128 + number)

        previous = {
            number: signal.signal(number, interrupted)
            for number in (signal.SIGTERM, signal.SIGINT)
        }
        try:
            try:
                code = process.wait(timeout=seconds)
                return code if code >= 0 else 128 - code
            except subprocess.TimeoutExpired:
                kill()
                lines = (
                    recorded.read_text(encoding="utf-8", errors="replace").splitlines()
                    if recorded.exists()
                    else []
                )
                print(
                    f"Action exceeded its {seconds:g} second timeout"
                    + (", in these phases:" if lines else ""),
                    *phases.report(lines, time.time()),
                    sep="\n",
                    file=sys.stderr,
                )
                process.wait()
                return 124
        finally:
            for number, handler in previous.items():
                signal.signal(number, handler)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seconds", type=float, required=True)
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args(argv)
    command = args.command[1:] if args.command[:1] == ["--"] else args.command
    if not math.isfinite(args.seconds) or args.seconds <= 0 or not command:
        parser.error("provide positive --seconds and a command after --")
    return run(command, args.seconds)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
