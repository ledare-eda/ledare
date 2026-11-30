# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Runfiles launcher for the native, headless netgen build."""

def _runfile_path(ctx, file):
    if file.short_path.startswith("../"):
        return file.short_path[3:]
    return ctx.workspace_name + "/" + file.short_path

def _netgen_binary_impl(ctx):
    cad_root = "/".join([
        part
        for part in [ctx.label.package, ctx.label.name + ".cad"]
        if part
    ])
    symlinks = {
        cad_root + "/netgen/tcl/" + file.basename: file
        for file in [ctx.file.script, ctx.file.tclnetgen, ctx.executable.netgenexec]
    }
    executable = ctx.actions.declare_file(ctx.label.name)
    ctx.actions.expand_template(
        template = ctx.file._launcher,
        output = executable,
        is_executable = True,
        substitutions = {
            "%{cad_root}": ctx.workspace_name + "/" + cad_root,
            "%{tcl_library}": _runfile_path(ctx, ctx.file.tcl_init).rpartition("/")[0],
            "%{workspace}": ctx.workspace_name,
        },
    )
    runfiles = ctx.runfiles(
        files = ctx.files.tcl_library,
        symlinks = symlinks,
    ).merge(ctx.attr.netgenexec[DefaultInfo].default_runfiles)
    return [DefaultInfo(executable = executable, runfiles = runfiles)]

netgen_binary = rule(
    implementation = _netgen_binary_impl,
    doc = "Headless netgen with its Tcl startup script, extension and Tcl library in runfiles.",
    executable = True,
    attrs = {
        "netgenexec": attr.label(executable = True, cfg = "target", mandatory = True),
        "script": attr.label(allow_single_file = True, mandatory = True),
        "tcl_init": attr.label(allow_single_file = True, mandatory = True),
        "tcl_library": attr.label_list(allow_files = True),
        "tclnetgen": attr.label(allow_single_file = True, mandatory = True),
        "_launcher": attr.label(
            allow_single_file = True,
            default = Label("//tools/netgen:netgen.sh.tpl"),
        ),
    },
)
