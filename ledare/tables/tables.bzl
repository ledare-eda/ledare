# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The tables that Ledare renders from build outputs, and a test of one.

A block's sign-off table, its qualification table and a project's own
tables, as blocks' areas, are no files in the source tree: each has a
writer, a binary that prints it, or writes it to the path that its
`--output` gives, and a launcher of the writer (`ledare_table`), tagged
`ledare_table`, by which `//ledare/tables:render` finds it and writes
the table into the directory that it is given, at the writer's package
(decisions/verification.md, "Ledare renders every block's and variant's
sign-off table, ...").
"""

load("@rules_python//python:py_test.bzl", "py_test")
load("//ledare:internal.bzl", "INTERNAL")
load("//ledare:language_versions.bzl", "PYTHON_VERSION")
load("//ledare:runfiles.bzl", _rlocationpath = "rlocationpath")
load("//ledare:single_cpu.bzl", "SINGLE_CPU_ENV")

visibility(INTERNAL)

# The tag by which `//ledare/tables:render` finds the launchers.
TAG = "ledare_table"

def _shell_quoted(text):
    return "'" + text.replace("'", "'\\''") + "'"

def _table_launcher_impl(ctx):
    writer = ctx.attr.writer[DefaultInfo]
    executable = writer.files_to_run.executable
    args = []
    for arg in ctx.attr.writer_args:
        expanded = ctx.expand_location(arg, ctx.attr.data)

        # Of a label's files, an argument each, as `bazel run` splits them.
        # A label with no files never gets here: its expansion fails the
        # analysis ("expands to no files").
        if arg.startswith("$(rlocationpaths ") and arg.endswith(")"):
            args += expanded.split(" ")
        else:
            args.append(expanded)
    path = ctx.label.package + "/" + ctx.attr.path
    out = ctx.actions.declare_file(ctx.label.name + ".sh")
    ctx.actions.write(
        out,
        "#!/bin/sh\nexec \"${RUNFILES_DIR:?}/\"%s %s \"--output=${1:?give the directory to write the table into}/\"%s\n" % (
            _shell_quoted(_rlocationpath(ctx, executable)),
            " ".join([_shell_quoted(arg) for arg in args]),
            _shell_quoted(path),
        ),
        is_executable = True,
    )
    runfiles = ctx.runfiles(files = [executable] + ctx.files.data)
    return [DefaultInfo(
        executable = out,
        runfiles = runfiles.merge_all(
            [writer.default_runfiles] + [target[DefaultInfo].default_runfiles for target in ctx.attr.data],
        ),
    )]

# A launcher of a table's writer: run with a directory, it runs the writer
# with `writer_args`, its `$(rlocationpath)`s expanded, and an argument that
# is a `$(rlocationpaths)` alone an argument a file, the same arguments as
# `bazel run` of the writer gets, and `--output=<directory>/<package>/
# <path>`, with RUNFILES_DIR set to the launcher's runfiles, which carry
# the writer's, `data` and what `data` carries, as a report's file of
# arguments carries the reports.
_table_launcher = rule(
    implementation = _table_launcher_impl,
    executable = True,
    attrs = {
        "data": attr.label_list(allow_files = True),
        "path": attr.string(mandatory = True),
        "writer": attr.label(mandatory = True, executable = True, cfg = "target"),
        "writer_args": attr.string_list(),
    },
)

def ledare_table(name, writer, path, writer_args = [], data = [], **kwargs):
    """The launcher of a table's writer, which `render` finds by its tag.

    Args:
      name: The launcher's name, the writer's with `_launcher`.
      writer: The writer, a binary that writes the table to the path that
        its `--output` gives.
      path: The table's file in the package's directory, as
        "<block>_signoff.md".
      writer_args: The writer's arguments, as its `args` give them to
        `bazel run`, but neither shell-quoted nor with `$$` for `$`; a
        `$(rlocationpath)` or `$(rlocationpaths)` names a label of `data`,
        and an argument that is a `$(rlocationpaths)` alone is an argument
        for each of the label's files.
      data: What the arguments name, whose runfiles the launcher carries.
      **kwargs: `testonly` and `visibility`, as the writer's.
    """
    _table_launcher(
        name = name,
        writer = writer,
        path = path,
        writer_args = writer_args,
        data = data,
        # Not manual: `bazel build //...` analyses and builds each launcher,
        # a small script, as the writer and its reports build there anyway.
        tags = kwargs.pop("tags", []) + [TAG],
        **kwargs
    )

def _quoted(text):
    """`text` as one argument of a test's `args`.

    Bazel replaces `$(...)` and `$$` in them, then splits them as a shell
    would.
    """
    return "'" + text.replace("$", "$$").replace("'", "'\\''") + "'"

def rendered_table_test(name, table, lines = [], parts = [], path = None, **kwargs):
    """A test that a table's launcher renders it with `lines` and `parts`.

    It runs the launcher, as `//ledare/tables:render` does, and checks
    that each of `lines` is a line of the table that it writes, and that
    each of `parts` is in a line of it, printing the table where one isn't
    (ledare/tables/rendered.py). So a fixture's test holds the
    lines of its table that its case is about, of a block without a layout
    or a spec, an unfinished one, a variant in another package, rather than
    its whole table, which every change of the table's words would move.

    Args:
      name: The test's name.
      table: The launcher, `<writer>_launcher`.
      lines: Lines that the table has, whole.
      parts: Parts of lines that the table has, of a line whose rest moves
        with what the fixture measures, as a figure.
      path: Where in the directory the launcher writes the table, if the
        test holds it.
      **kwargs: As a test's, as `size`.
    """
    py_test(
        python_version = PYTHON_VERSION,
        name = name,
        size = kwargs.pop("size", "small"),
        main_module = "ledare.tables.rendered",
        args = ["--launcher=$(rlocationpath %s)" % table] + ([_quoted("--path=" + path)] if path else []) + [
            _quoted("--line=" + line)
            for line in lines
        ] + [
            _quoted("--part=" + part)
            for part in parts
        ],
        data = [table],
        env = SINGLE_CPU_ENV | (kwargs.pop("env", None) or {}),
        deps = ["//ledare/tables:rendered"],
        **kwargs
    )
