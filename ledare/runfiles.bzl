# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Runfiles paths for rules and Python code."""

# Ledare’s canonical repository, including when it is a dependency.
LEDARE_REPOSITORY = Label("//ledare:BUILD.bazel").workspace_name or "_main"

def rlocationpath(ctx, file):
    """The File's path in the runfiles, as `$(rlocationpath)` gives it."""
    if file.short_path.startswith("../"):
        return file.short_path[len("../"):]
    return ctx.workspace_name + "/" + file.short_path

def _python_runfiles_repo_impl(ctx):
    repository = ctx.label.repo_name or ctx.workspace_name
    ctx.actions.write(ctx.outputs.out, "REPOSITORY = %s\n" % repr(repository))

python_runfiles_repo = rule(
    implementation = _python_runfiles_repo_impl,
    attrs = {"out": attr.output(mandatory = True)},
)
