# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A toolbox program of the layout pools, as a PDK's pool entry names it.

`pool_program` gives a planner's or the readings' Rust binary the provider by
which `ledare_pool` (ledare/pdk_checks.bzl) holds a pool's `planner` and
`readings_program` to the pool's kind: the framework's rounds and readings
action take their programs from the PDK's pool entry, so no framework default
is left to hold a PDK's program to (proposals/done/pdk_packages.md, "Step 2's
toolbox split", 2.13)."""

load("//ledare:pdk_checks.bzl", "POOL_KINDS", "PdkPoolProgramInfo")

visibility("private")

def _pool_program_impl(ctx):
    if bool(ctx.attr.plans) == bool(ctx.attr.reads):
        fail("%s: a pool's program plans one kind of pool (`plans`) or reads the pools' results (`reads`), one of them" % ctx.label)
    for kind in ctx.attr.reads:
        if kind not in POOL_KINDS:
            fail("%s: `reads` names %r, none of the pool kinds (%s)" % (ctx.label, kind, ", ".join(POOL_KINDS)))
    program = ctx.attr.program[DefaultInfo].files_to_run.executable
    executable = ctx.actions.declare_file(ctx.label.name)
    ctx.actions.symlink(output = executable, target_file = program, is_executable = True)
    runfiles = ctx.runfiles(files = [executable, program]).merge(
        ctx.attr.program[DefaultInfo].default_runfiles,
    )
    return [
        DefaultInfo(executable = executable, files = depset([executable]), runfiles = runfiles),
        PdkPoolProgramInfo(plans = ctx.attr.plans, reads = ctx.attr.reads),
    ]

# `program`, a Rust binary, under this target's name, stating what it does of
# the layout pools (`PdkPoolProgramInfo`): the pool kind that a planner plans,
# or the pools whose results the readings' program reads.
pool_program = rule(
    implementation = _pool_program_impl,
    attrs = {
        "plans": attr.string(values = [""] + POOL_KINDS),
        # The binary, in this target's configuration, the exec one where a
        # pool entry names it.
        "program": attr.label(mandatory = True, executable = True, cfg = "target"),
        "reads": attr.string_list(),
    },
    executable = True,
)
