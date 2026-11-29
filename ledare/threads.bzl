# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The main module of a program that `bazel run` may start: its command
line handed to threads.run (ledare/threads.py), which holds BLAS and
OpenMP to one thread before the program imports numpy or scipy, as Bazel
holds its actions and tests by their environment."""

load("@rules_python//python:py_library.bzl", "py_library")

_MAIN = '''"""The main module of {module}'s binaries: its command line, with
BLAS and OpenMP held to one thread (ledare/threads.py), as `bazel run`
doesn't hold a program as Bazel holds its actions and tests. Written by
`threads_main` (ledare/threads.bzl)."""

from __future__ import annotations

import os
import sys

from ledare import threads

if __name__ == "__main__":
    # The program's own file, beside this one, by which its usage and its
    # errors name it, as they did when it was its binaries' main module.
    sys.argv[0] = os.path.join(os.path.dirname(sys.argv[0]), "{program}.py")
    sys.exit(threads.run("{module}", sys.argv[1:]))
'''

def _main_file_impl(ctx):
    ctx.actions.write(ctx.outputs.out, _MAIN.format(
        module = ctx.attr.module,
        program = ctx.attr.module.split(".")[-1],
    ))

_main_file = rule(
    implementation = _main_file_impl,
    attrs = {
        "module": attr.string(mandatory = True),
        "out": attr.output(mandatory = True),
    },
)

def threads_main(name, module, program, **kwargs):
    """A main module for `module`'s binaries that runs it through threads.run.

    A library of one module, `<name>.py`, which hands its command line to
    `module`'s `main` through threads.run. A program's binary names it as its `main_module`, as the sweep's names
    ledare/sweep/main.py, so that the program holds BLAS and OpenMP to one
    thread wherever it runs, `bazel run` and `bazel-bin` included: its
    module imports numpy or scipy at its top, so it can't set the variables
    itself.

    Args:
      name: The library, and its module's name in its package.
      module: The program's module, as "ledare.signoff.hot_carriers.hot_carriers_plan".
      program: The program's library, which has `module`.
      **kwargs: Passed to py_library, as `visibility`.
    """
    _main_file(
        name = name + "_file",
        module = module,
        out = name + ".py",
        visibility = ["//visibility:private"],
    )
    py_library(
        name = name,
        srcs = [name + ".py"],
        deps = [program, "//ledare:threads"],
        **kwargs
    )
