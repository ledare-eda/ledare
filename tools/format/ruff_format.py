"""Run Ruff import sorting and formatting as one formatter."""

import os
import subprocess
import sys
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from tools.format.ruff_runfile import RUFF_RUNFILE


def _run(ruff: str, args: Sequence[str], files: Sequence[str]) -> int:
    return subprocess.run(
        [ruff, *args, *files],
        env={**os.environ, "RAYON_NUM_THREADS": "1"},
        check=False,
    ).returncode


def main(argv: Sequence[str]) -> int:
    if len(argv) < 2:
        print(f"usage: {argv[0]} <check|fix> [files...]", file=sys.stderr)
        return 2

    runfiles_dir = runfiles.Create()
    if runfiles_dir is None:
        print("failed to initialize Bazel runfiles", file=sys.stderr)
        return 2

    ruff = runfiles_dir.Rlocation(RUFF_RUNFILE)
    if ruff is None:
        print(f"failed to locate Ruff runfile: {RUFF_RUNFILE}", file=sys.stderr)
        return 2

    mode = argv[1]
    files = list(argv[2:])
    workspace_directory = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
    if workspace_directory:
        workspace = Path(workspace_directory)
        files = [
            str(path if path.is_absolute() else workspace / path)
            for file in files
            if (path := Path(file))
        ]

    if mode == "check":
        import_status = _run(
            ruff,
            ["check", "--select", "I", "--force-exclude"],
            files,
        )
        format_status = _run(
            ruff,
            ["format", "--check", "--force-exclude", "--diff"],
            files,
        )
        return import_status if import_status != 0 else format_status

    if mode == "fix":
        import_status = _run(
            ruff,
            ["check", "--select", "I", "--fix-only", "--force-exclude"],
            files,
        )
        if import_status != 0:
            return import_status
        return _run(ruff, ["format", "--force-exclude"], files)

    print(f"unknown mode: {mode}", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
