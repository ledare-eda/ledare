# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A toolbox check report program, as a PDK's check tool names it.

`check_program` gives a `pool_check` or `signoff` report's Rust binary the
provider (`PdkCheckProgramInfo`) by which `ledare_check_tool`
(`ledare/pdk_checks.bzl`) holds a `pool_check` tool's `readings` to what the
program reads and holds both shapes' `config` targets' `PdkCheckConfigInfo`
`hazards` to the hazards the program's configuration answers
(proposals/done/pdk_packages.md, "Step 2's toolbox split", 2.14 and 2.16). Each
pool-check program refuses a readings file of another kind too (`held_kind` in
pool_config.rs)."""

load("//ledare:pdk_checks.bzl", "POOL_READINGS", "PdkCheckProgramInfo")

visibility(["//ledare/toolbox/signoff/..."])

def _check_program_impl(ctx):
    readings = ctx.attr.readings
    if readings and readings not in POOL_READINGS:
        fail("%s: `readings` %r is none of `POOL_READINGS` (%s)" % (
            ctx.label,
            readings,
            ", ".join(POOL_READINGS),
        ))
    seen_hazards = {}
    for hazard in ctx.attr.hazards:
        if not hazard:
            fail("%s: `hazards` entries cannot be empty" % ctx.label)
        if hazard in seen_hazards:
            fail("%s: `hazards` lists %r more than once" % (ctx.label, hazard))
        seen_hazards[hazard] = True
    program = ctx.attr.program[DefaultInfo].files_to_run.executable
    executable = ctx.actions.declare_file(ctx.label.name)
    ctx.actions.symlink(output = executable, target_file = program, is_executable = True)
    runfiles = ctx.runfiles(files = [executable, program]).merge(
        ctx.attr.program[DefaultInfo].default_runfiles,
    )
    runner = ctx.attr.program[DefaultInfo].files_to_run if ctx.attr.forward_runner else None
    return [
        DefaultInfo(executable = executable, files = depset([executable]), runfiles = runfiles),
        PdkCheckProgramInfo(
            hazards = sorted(seen_hazards),
            program = ctx.label,
            readings = readings,
            runner = runner,
        ),
    ]

# `program`, a Rust binary, under this target's name, stating which pool
# readings it reads (if any) and which hazards its configuration answers
# (`PdkCheckProgramInfo`).
check_program = rule(
    implementation = _check_program_impl,
    attrs = {
        "forward_runner": attr.bool(
            default = False,
            doc = "If True, report actions run `program`'s `FilesToRunProvider` directly rather than this wrapper's symlink.",
        ),
        "hazards": attr.string_list(
            mandatory = True,
            doc = "The `ledare.HazardAnswers` hazard names (`answers` values) that this program's configuration answers (`[]` if none).",
        ),
        # The binary, in this target's configuration, the exec one where a
        # check tool names it.
        "program": attr.label(mandatory = True, executable = True, cfg = "target"),
        "readings": attr.string(
            default = "",
            values = [""] + POOL_READINGS,
            doc = "For a `pool_check` program, the pool readings key (`POOL_READINGS`) it reads; empty for a `signoff` program.",
        ),
    },
    executable = True,
)
