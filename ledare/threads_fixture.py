# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The program that threads_test runs in a child process, through
threads.run and through the main module that threads.bzl's `threads_main`
writes of it: it parses its command line, as the checks' programs do,
whose usage and errors name it; loads numpy and scipy, has their BLAS
multiply and factor matrices large enough to spread over threads; and
prints its arguments, the variables of `threads.CAPS` and its process's
threads."""

from __future__ import annotations

import argparse
import json
import os
from collections.abc import Sequence

import psutil

from ledare import threads


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description="threads_test's program.")
    parser.add_argument("word")
    parser.add_argument("--b", action="store_true")
    parser.parse_args(argv)
    import numpy
    import scipy.linalg

    a = numpy.ones((400, 400))
    scipy.linalg.lu_factor(a @ a + numpy.eye(400))
    caps = {name: os.environ.get(name) for name in threads.CAPS}
    count = psutil.Process().num_threads()
    print(json.dumps({"argv": list(argv), "caps": caps, "threads": count}))
    return 3
