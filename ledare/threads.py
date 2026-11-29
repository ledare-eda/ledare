# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds a program's numeric libraries to one thread each, as Bazel's
tests and actions are held by their environment (.bazelrc's `--test_env`,
single_cpu.bzl), for a program that runs outside them: a sweep's, which
`bazel run` starts in the shell's environment, and whose worker
processes, forked from it, took 47 to 78 threads each in numpy's and
scipy's BLAS and OpenMP without, and the binary of a block's check that
numpy or scipy reaches, run by hand, which took up to 31
(decisions/netlists_and_simulation.md, "Every Bazel action and test uses
one CPU unless it declares more").

The libraries read the variables when they load, so a program's main
module hands its command line's module to `run` before it imports numpy,
scipy or anything that does, as ledare/sweep/main.py does, and the main
modules that threads.bzl's `threads_main` writes for the checks'
programs: `run` sets the variables, imports the module and calls its
`main`, and refuses to where either library has loaded already. What a
program runs at once is its own processes and pools, as a sweep's
`--jobs` and `--workers` state.
"""

from __future__ import annotations

import importlib
import os
import sys
from collections.abc import Sequence

# The variables that hold BLAS and OpenMP to one thread, as .bazelrc's
# `--test_env` and single_cpu.bzl's `SINGLE_CPU_ENV` set them.
CAPS = (
    "MKL_NUM_THREADS",
    "OMP_NUM_THREADS",
    "OPENBLAS_NUM_THREADS",
    "VECLIB_MAXIMUM_THREADS",
)

# The libraries that start their threads as they load.
_NUMERIC = ("numpy", "scipy")


def run(module: str, argv: Sequence[str]) -> int:
    """`main(argv)` of `module`, imported once the variables of `CAPS` are
    each 1, whatever they were. Raises RuntimeError if numpy or scipy has
    loaded already, as their threads would then be the machine's."""
    loaded = [name for name in _NUMERIC if name in sys.modules]
    if loaded:
        raise RuntimeError(
            f"{' and '.join(loaded)} loaded before their threads were held to "
            f"one: hand {module} to threads.run before anything imports them"
        )
    for name in CAPS:
        os.environ[name] = "1"
    return int(importlib.import_module(module).main(argv))
