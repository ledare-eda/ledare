# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A Rust program exposed under its own name in the exec configuration.

A binary that build actions run (`cfg = "exec"`) is built optimized for the
build's machine. When a test's `data` or a rule's `cfg = "target"` attribute
references a `rust_binary` directly, Bazel builds a second, unoptimized copy in
the target configuration (`fastbuild`), which makes layout drawing and other
heavy tools many times slower in tests and duplicates compilation. Wrapping the
`rust_binary` in `exec_program` transitions its build to `cfg = "exec"` while
keeping its target name, executable path and runfiles intact for both build
actions and tests.
"""

load(":internal.bzl", "INTERNAL")

visibility(INTERNAL)

def exec_program_default_info(ctx):
    """Builds the symlink executable and merged runfiles for an `exec_program`.

    Args:
      ctx: Rule context with a `program` executable attribute.

    Returns:
      DefaultInfo exposing the symlink executable, its single-file output, and
      the merged runfiles of `ctx.attr.program`.
    """
    program = ctx.attr.program[DefaultInfo].files_to_run.executable
    executable = ctx.actions.declare_file(ctx.label.name)
    ctx.actions.symlink(output = executable, target_file = program, is_executable = True)
    runfiles = ctx.runfiles(files = [executable, program]).merge(
        ctx.attr.program[DefaultInfo].default_runfiles,
    )
    return DefaultInfo(
        executable = executable,
        files = depset([executable]),
        runfiles = runfiles,
    )

def _exec_program_impl(ctx):
    return [exec_program_default_info(ctx)]

# `program`, a binary, built in the exec configuration (`cfg = "exec"`) and
# exposed under this target's name with its runfiles, so tests and
# `cfg = "target"` callers run the same optimized binary as build actions.
exec_program = rule(
    implementation = _exec_program_impl,
    attrs = {
        "program": attr.label(mandatory = True, executable = True, cfg = "exec"),
    },
    executable = True,
)
