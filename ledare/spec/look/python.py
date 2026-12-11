# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a look's `<name>_python` runs (proposals/looks.md, step 5; "PyArrow"):
a Python script, or a line given with `-c`, with PyArrow and numpy, and the
look's tables' directory as its first argument, `sys.argv[1]`, the arguments
after it following.

    bazel run //scratch/looks:decisions_python -- read.py
    bazel run //scratch/looks:decisions_python -- -c 'import sys; print(sys.argv[1])'

`bazel run` runs a program in its runfiles, so a script's relative path is
resolved against the directory that `bazel run` was started in
(`BUILD_WORKING_DIRECTORY`), and the script runs there, as
`python read.py <tables>` would: a file that it writes lands beside it. The
tables' directory is given absolute. Run from `bazel-bin` with its runfiles
built, a relative path is the working directory's.
"""

import os
import runpy
import sys
from pathlib import Path

from python.runfiles import runfiles

USAGE = "usage: <name>_python SCRIPT [ARGUMENT ...] | -c COMMAND [ARGUMENT ...]"


def tables_directory(path: str) -> Path:
    """The look's tables' directory, absolute, of its runfiles path `path`."""
    found_runfiles = runfiles.Create()
    found = found_runfiles.Rlocation(path) if found_runfiles is not None else None
    if not found or not Path(found).is_dir():
        raise SystemExit(f"the look's tables, {path}, are in no runfiles")
    return Path(found).absolute()


def run(tables: Path, arguments: list[str], started: Path) -> None:
    """Runs the script or the `-c` command that `arguments` give, with
    `tables` as its first argument, in `started`."""
    if not arguments or arguments[0] in ("-h", "--help"):
        raise SystemExit(USAGE)
    os.chdir(started)
    if arguments[0] == "-c":
        if len(arguments) < 2:
            raise SystemExit(USAGE)
        sys.argv = ["-c", str(tables), *arguments[2:]]
        sys.path.insert(0, "")
        code = compile(arguments[1], "<string>", "exec")
        exec(code, {"__name__": "__main__", "__builtins__": __builtins__})  # noqa: S102
        return
    script = started / arguments[0]
    if not script.is_file():
        raise SystemExit(f"{script}: no such script")
    sys.argv = [str(script), str(tables), *arguments[1:]]
    sys.path.insert(0, str(script.parent))
    runpy.run_path(str(script), run_name="__main__")


def main(path: str) -> None:
    """Runs what the command line gives on the look's tables at the
    runfiles path `path`, which its target's generated main names."""
    tables = tables_directory(path)
    started = Path(os.environ.get("BUILD_WORKING_DIRECTORY") or os.getcwd())
    run(tables, sys.argv[1:], started)
