# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Formatting commands and a hermetic source lint target for adopting projects."""

load("@rules_python//python:py_binary.bzl", "py_binary")
load("//ledare:language_versions.bzl", "PYTHON_VERSION")

def ledare_format(name = "format"):
    """Declare in-place formatting and a read-only `.check` command.

    Args:
      name: The formatter target; the checking target is `name + ".check"`.
    """
    for suffix, mode in [("", "fix"), (".check", "check")]:
        py_binary(
            name = name + suffix,
            main_module = "ledare.format.runner",
            args = [mode],
            python_version = PYTHON_VERSION,
            deps = [Label("//ledare/format:runner_library")],
        )

def _ledare_lint_impl(ctx):
    report = ctx.actions.declare_file(ctx.label.name + ".out")
    args = ctx.actions.args()
    args.add("lint")
    args.add(report, format = "--report=%s")
    args.add(ctx.file.python_config, format = "--python-config=%s")
    for path in ctx.attr.paths:
        args.add(path, format = "--path=%s")
    for file in ctx.files.srcs:
        name = file.path.removeprefix(file.owner.workspace_root + "/") if file.owner.workspace_root else file.path
        args.add(file, format = "--source=%s")
        args.add(name.removesuffix(".source"), format = "--name=%s")
    args.use_param_file("@%s", use_always = True)
    args.set_param_file_format("multiline")
    ctx.actions.run(
        executable = ctx.executable._runner,
        arguments = [args],
        inputs = ctx.files.srcs + [ctx.file.python_config],
        outputs = [report],
        mnemonic = "LedareSourceLint",
        progress_message = "Checking block source files and Markdown links",
    )
    return [
        DefaultInfo(files = depset()),
        OutputGroupInfo(rules_lint_human = depset([report])),
    ]

ledare_lint = rule(
    implementation = _ledare_lint_impl,
    doc = "Checks source formatting, Python and Starlark lint, and local Markdown links in the lint output group.",
    attrs = {
        "paths": attr.string_list(mandatory = True),
        "python_config": attr.label(allow_single_file = True, mandatory = True),
        "srcs": attr.label_list(allow_files = True),
        "_runner": attr.label(
            default = "//ledare/format:runner",
            executable = True,
            cfg = "exec",
        ),
    },
)
