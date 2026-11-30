# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Run the pinned Ruff with one Rayon worker, including as a build tool."""

import os
import sys

from python.runfiles import runfiles

from third_party.lint.ruff_runfile import RUFF_RUNFILE


def main() -> None:
    files = runfiles.Create()
    if files is None:
        raise RuntimeError("cannot locate Ruff's runfiles")
    executable = files.Rlocation(RUFF_RUNFILE)
    if executable is None:
        raise FileNotFoundError(RUFF_RUNFILE)
    os.environ["RAYON_NUM_THREADS"] = "1"
    os.execv(executable, [executable, *sys.argv[1:]])


if __name__ == "__main__":
    main()
