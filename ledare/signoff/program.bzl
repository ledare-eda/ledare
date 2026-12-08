# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A check's Rust program as a sweep and the tests run it, through
ledare/signoff/programs.py: the program that a block's action runs, built for
the build's own machine (`cfg = "exec"`), optimized, as the action's is, not
a second build of it in the target's configuration, which a test's is
(fastbuild) and which ran the voltage check's report of the largest blocks
some twenty times slower."""

LedareProgramInfo = provider(
    doc = """Which program an `exec_program` runs, through any `exec_program`
    between, so that a check tool's validation (`ledare/pdk_checks.bzl`) knows
    Ledare's program behind the symlink that this rule's executable is.""",
    fields = {
        "builder": "Label: the target that builds the executable that the symlink points to.",
    },
)

PdkCheckProgramInfo = provider(
    doc = """Which pool readings a toolbox check report program reads and which
    `ledare.HazardAnswers` hazards its configuration answers, which it states
    (`check_program`) and `ledare_check_tool` (`ledare/pdk_checks.bzl`) holds a
    `pool_check` or `signoff` tool to: a pool-check program given another
    check's readings, of the same message, would find nothing in them and pass
    with nothing checked, and a tool whose `config` fills different hazards
    than its program answers would leave PDK estimates unchecked
    (proposals/done/pdk_packages.md, "Step 2's toolbox split", 2.14). Forwarded
    through `exec_program`.""",
    fields = {
        "hazards": "Sorted unique list of `ledare.HazardAnswers` hazard names (`answers` values) that this program's configuration answers.",
        "program": "Label: the toolbox program target that states `readings` and `hazards`.",
        "readings": "For a `pool_check` program, the key of the pool's readings file (`POOL_READINGS`) that this program reads; empty string for a `signoff` program.",
        "runner": "Optional `FilesToRunProvider` run by the report action instead of the wrapper's own symlink, preserving the wrapped binary's action inputs.",
    },
)

def _exec_program_impl(ctx):
    program = ctx.attr.program[DefaultInfo].files_to_run.executable
    executable = ctx.actions.declare_file(ctx.label.name)
    ctx.actions.symlink(output = executable, target_file = program, is_executable = True)
    runfiles = ctx.runfiles(files = [executable, program]).merge(
        ctx.attr.program[DefaultInfo].default_runfiles,
    )
    inner = ctx.attr.program
    builder = inner[LedareProgramInfo].builder if LedareProgramInfo in inner else program.owner
    providers = [
        DefaultInfo(executable = executable, files = depset([executable]), runfiles = runfiles),
        LedareProgramInfo(builder = builder),
    ]
    if PdkCheckProgramInfo in inner:
        providers.append(inner[PdkCheckProgramInfo])
    return providers

# `program`, a binary, as the action that runs it builds it, under this
# target's name in its package's runfiles, where programs.py's `run` finds it.
exec_program = rule(
    implementation = _exec_program_impl,
    attrs = {
        "program": attr.label(mandatory = True, executable = True, cfg = "exec"),
    },
    executable = True,
)
