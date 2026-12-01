# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The files that an action that runs a tool holds in its key."""

load("//ledare:internal.bzl", "INTERNAL")

visibility(INTERNAL)

def _tool_files_impl(ctx):
    tool = ctx.attr.tool[DefaultInfo]
    runfiles = tool.default_runfiles
    files = depset(
        [tool.files_to_run.executable] + [
            entry.target_file
            for entry in runfiles.symlinks.to_list() + runfiles.root_symlinks.to_list()
        ],
        transitive = [runfiles.files],
    )
    out = ctx.actions.declare_file(ctx.label.name + ".txt")
    ctx.actions.write(out, "".join(sorted([file.short_path + "\n" for file in files.to_list()])))
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

# The files of `tool` and of its runfiles, in the execution configuration, as
# an action runs it: a line each, by its short path (`../<repository>/...`
# for an external repository's file), sorted.
tool_files = rule(
    implementation = _tool_files_impl,
    attrs = {"tool": attr.label(mandatory = True, executable = True, cfg = "exec")},
)
