# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A toolbox pool-check report program, as a PDK's check tool names it.

`check_program` gives a pool-check report's Rust binary the provider
(`PdkCheckProgramInfo`) by which `ledare_check_tool` (`ledare/pdk_checks.bzl`)
holds a `pool_check` tool's `readings` to what the program reads: every pool
check's program states it so, as the map of Ledare's unmoved programs went in
2.16 (proposals/pdk_packages.md, "Step 2's toolbox split", 2.14 and 2.16).
Each program refuses a readings file of another kind too (`held_kind` in
pool_config.rs)."""

load("//ledare:pdk_checks.bzl", "POOL_READINGS", "PdkCheckProgramInfo")

visibility(["//ledare/toolbox/signoff/..."])

def _check_program_impl(ctx):
    if ctx.attr.readings not in POOL_READINGS:
        fail("%s: `readings` %r is none of `POOL_READINGS` (%s)" % (
            ctx.label,
            ctx.attr.readings,
            ", ".join(POOL_READINGS),
        ))
    program = ctx.attr.program[DefaultInfo].files_to_run.executable
    executable = ctx.actions.declare_file(ctx.label.name)
    ctx.actions.symlink(output = executable, target_file = program, is_executable = True)
    runfiles = ctx.runfiles(files = [executable, program]).merge(
        ctx.attr.program[DefaultInfo].default_runfiles,
    )
    return [
        DefaultInfo(executable = executable, files = depset([executable]), runfiles = runfiles),
        PdkCheckProgramInfo(program = ctx.label, readings = ctx.attr.readings),
    ]

# `program`, a Rust binary, under this target's name, stating which pool
# readings it reads (`PdkCheckProgramInfo`).
check_program = rule(
    implementation = _check_program_impl,
    attrs = {
        # The binary, in this target's configuration, the exec one where a
        # check tool names it.
        "program": attr.label(mandatory = True, executable = True, cfg = "target"),
        "readings": attr.string(mandatory = True, values = POOL_READINGS),
    },
    executable = True,
)
