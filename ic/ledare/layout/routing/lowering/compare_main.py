"""The comparison's program, `:compare`: compare.py's command line, with
BLAS and OpenMP held to one thread in its process and in the worker
processes that lower the Python's side, each of which loads numpy anew,
which `bazel run` doesn't hold as `bazel test` holds a test
(ic/ledare/threads.py). A module of its own, as the variables must be set
before compare.py imports numpy."""

from __future__ import annotations

import sys

from ic.ledare import threads

if __name__ == "__main__":
    sys.exit(threads.run("ic.ledare.layout.routing.lowering.compare", sys.argv[1:]))
