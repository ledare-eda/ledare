# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The program of a block's sweep, ledare_block's `name_sweep`: sweep.py's
command line, with BLAS and OpenMP held to one thread in its process and
in the worker processes that it spawns, which inherit its environment,
which `bazel run` doesn't hold as `bazel test` holds a test
(ledare/threads.py). A module of its own, as the variables must be set
before sweep.py imports numpy.
"""

from __future__ import annotations

import sys

from ledare import threads

if __name__ == "__main__":
    sys.exit(threads.run("ledare.sweep.sweep", sys.argv[1:]))
