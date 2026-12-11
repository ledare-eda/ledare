# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Reads a session's deck run by hand (docs/simulations.md, "Running a
session's deck by hand"): a Python script, or a line given with `-c`, with
Ledare's pinned PyArrow and numpy, and the run's directory, absolute, as its
first argument, `sys.argv[1]`, as a look's `<name>_python` gives a look's
tables (ledare/spec/look/python.py):

    bazel run @ledare//ledare/toolbox/ngspice/session_deck:python -- run1 read.py
    bazel run @ledare//ledare/toolbox/ngspice/session_deck:python -- run1 -c 'import sys; print(sys.argv[1])'

The directory and a script's relative path are the directory's that the
command was started in, and the script runs there.
"""

import os
import sys
from pathlib import Path

from ledare.spec.look.python import run

USAGE = "usage: python DIRECTORY SCRIPT [ARGUMENT ...] | python DIRECTORY -c COMMAND [ARGUMENT ...]"


def main() -> None:
    """Runs what the command line gives on the directory that it names."""
    if len(sys.argv) < 3 or sys.argv[1] in ("-h", "--help"):
        raise SystemExit(USAGE)
    started = Path(os.environ.get("BUILD_WORKING_DIRECTORY") or os.getcwd())
    directory = (started / sys.argv[1]).absolute()
    if not directory.is_dir():
        raise SystemExit(f"{directory}: no such directory")
    run(directory, sys.argv[2:], started)


if __name__ == "__main__":
    main()
