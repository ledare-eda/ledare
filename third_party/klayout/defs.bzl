# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Bazel rules that wrap the KLayout build; see //third_party/klayout."""

def _opt_impl(_settings, _attr):
    return {"//command_line_option:compilation_mode": "opt"}

_opt = transition(
    implementation = _opt_impl,
    inputs = [],
    outputs = ["//command_line_option:compilation_mode"],
)

def _runfile_path(ctx, file):
    """Returns the path of `file` below a runfiles root."""
    if file.short_path.startswith("../"):
        return file.short_path[3:]
    return ctx.workspace_name + "/" + file.short_path

def _klayout_binary_impl(ctx):
    strmrun = ctx.attr.strmrun[0][DefaultInfo]

    # The directory that holds the standard library's top-level files, such as
    # set.rb.
    stdlib = [
        _runfile_path(ctx, f).rpartition("/")[0]
        for f in ctx.files.ruby_stdlib
        if f.basename == "set.rb" and f.dirname.endswith("/lib/ruby/3.4.0")
    ]
    if len(stdlib) != 1:
        fail("cannot find set.rb at the top of ruby_stdlib")

    # The native extensions and rbconfig.rb share an architecture directory,
    # whose name also contains the release's Darwin version on macOS.
    archlib = [
        _runfile_path(ctx, f).rpartition("/")[0]
        for f in ctx.files.ruby_stdlib
        if f.basename == "rbconfig.rb"
    ]
    if len(archlib) != 1:
        fail("cannot find rbconfig.rb in ruby_stdlib's architecture directory")

    executable = ctx.actions.declare_file(ctx.label.name)
    ctx.actions.expand_template(
        template = ctx.file._launcher,
        output = executable,
        is_executable = True,
        substitutions = {
            "%{archlib}": archlib[0],
            "%{stdlib}": stdlib[0],
            "%{strmrun}": _runfile_path(ctx, ctx.executable.strmrun),
        },
    )

    runfiles = ctx.runfiles(
        files = [ctx.executable.strmrun] + ctx.files.ruby_stdlib,
    ).merge(strmrun.default_runfiles)

    return [DefaultInfo(executable = executable, runfiles = runfiles)]

klayout_binary = rule(
    implementation = _klayout_binary_impl,
    doc = "An optimized KLayout strmrun that finds Ruby's standard library in its runfiles.",
    executable = True,
    attrs = {
        "ruby_stdlib": attr.label(
            doc = "Ruby's standard library, from lib/ruby/<version>.",
            allow_files = True,
            mandatory = True,
        ),
        "strmrun": attr.label(
            doc = "The strmrun executable, built with its dependencies in opt mode.",
            executable = True,
            cfg = _opt,
            mandatory = True,
        ),
        "_launcher": attr.label(
            allow_single_file = True,
            default = Label("//third_party/klayout:strmrun.sh.tpl"),
        ),
    },
)
