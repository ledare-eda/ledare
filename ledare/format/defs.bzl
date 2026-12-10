# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Formatting commands and a hermetic source lint target for adopting projects."""

load("@rules_python//python:py_binary.bzl", "py_binary")
load("//ledare:language_versions.bzl", "PYTHON_VERSION")

_FORMATTERS = ["schi", "stk", "spec", "bench", "look", "star", "py", "bazel", "bzl", "md"]
_CHECKERS = [item for item in _FORMATTERS if item != "py"] + ["ruff", "markdown_links"]

def _validate_selection(items, allowed):
    for item in items:
        if item not in allowed:
            fail("Unknown formatter/checker %r; choose from %s" % (item, allowed))

def _ledare_format_impl(name, visibility, formatters):
    _validate_selection(formatters, _FORMATTERS)
    for suffix, mode in [("", "fix"), (".check", "check")]:
        py_binary(
            name = name + suffix,
            main_module = "ledare.format.runner",
            args = [mode, "--formatters=" + ",".join(formatters)],
            python_version = PYTHON_VERSION,
            deps = [Label("//ledare/format:runner_library")],
            visibility = visibility,
        )

ledare_format = macro(
    implementation = _ledare_format_impl,
    doc = "Declare in-place formatting and a read-only `.check` command for the selected formats.",
    attrs = {
        "formatters": attr.string_list(
            mandatory = True,
            configurable = False,
            doc = "Formats to enable: schi, stk, spec, bench, look, star, py, bazel, bzl, md.",
        ),
    },
)

def _ledare_lint_impl(ctx):
    _validate_selection(ctx.attr.checkers, _CHECKERS)
    report = ctx.actions.declare_file(ctx.label.name + ".out")
    args = ctx.actions.args()
    args.add("lint")
    args.add("--checkers=" + ",".join(ctx.attr.checkers))
    args.add(report, format = "--report=%s")
    if ctx.file.python_config:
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
        inputs = ctx.files.srcs + ctx.files.python_config,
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
        "checkers": attr.string_list(
            mandatory = True,
            doc = "Checks to enable: schi, stk, spec, bench, look, star, bazel, bzl, md, ruff, markdown_links.",
        ),
        "paths": attr.string_list(mandatory = True),
        "python_config": attr.label(allow_single_file = True),
        "srcs": attr.label_list(allow_files = True),
        "_runner": attr.label(
            default = "//ledare/format:runner",
            executable = True,
            cfg = "exec",
        ),
    },
)
