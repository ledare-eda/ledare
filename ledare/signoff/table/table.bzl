# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The rules of a block's or a variant's sign-off table, which
`_signoff_table` in ledare/ledare.bzl makes of every table: its binary,
`name_signoff_table` (`signoff_table_binary`), a script that runs the
crate's binary, //ledare/signoff/table:signoff_table, on the table's file
of arguments, as `bazel run` runs it; and its consistency test,
`name_signoff_table_consistency_test` (`signoff_table_consistency_test`),
which runs that binary and holds its markdown and its data to the table
that the crate composes, and the data's words to its structure
(consistency_main.rs; decisions/verification.md, "The sign-off table is
data: ...")."""

load("//ledare:users.bzl", "USERS")

visibility(USERS)

def _rlocationpath(ctx, file):
    """`file`'s path in the runfiles, as `$(rlocationpath)` gives it."""
    if file.short_path.startswith("../"):
        return file.short_path[len("../"):]
    return ctx.workspace_name + "/" + file.short_path

def _quoted(text):
    return "'" + text.replace("'", "'\\''") + "'"

def _one(ctx, target, what):
    files = target[DefaultInfo].files.to_list()
    if len(files) != 1:
        fail("%s: %s is %d files, not one" % (ctx.label, what, len(files)))
    return files[0]

# A script's lines that find its runfiles where neither `RUNFILES_DIR` nor
# a test's `TEST_SRCDIR` says them: beside it, as `bazel run` makes them.
_RUNFILES = """\
if [ -z "${RUNFILES_DIR:-}" ]; then
  if [ -n "${TEST_SRCDIR:-}" ]; then
    RUNFILES_DIR="$TEST_SRCDIR"
  else
    RUNFILES_DIR="$0.runfiles"
  fi
fi
export RUNFILES_DIR
"""

def _binary_impl(ctx):
    table = ctx.attr._table[DefaultInfo].files_to_run.executable
    arguments = _one(ctx, ctx.attr.arguments, "arguments")
    args = ["--target=" + ctx.attr.target, "@" + _rlocationpath(ctx, arguments)]
    script = ctx.actions.declare_file(ctx.label.name + ".sh")
    ctx.actions.write(
        script,
        "#!/bin/sh\n%sexec \"$RUNFILES_DIR/\"%s %s \"$@\"\n" % (
            _RUNFILES,
            _quoted(_rlocationpath(ctx, table)),
            " ".join([_quoted(arg) for arg in args]),
        ),
        is_executable = True,
    )
    runfiles = ctx.runfiles(files = [table, arguments])
    return [DefaultInfo(
        executable = script,
        runfiles = runfiles.merge_all([
            ctx.attr._table[DefaultInfo].default_runfiles,
            ctx.attr.arguments[DefaultInfo].default_runfiles,
        ]),
    )]

signoff_table_binary = rule(
    implementation = _binary_impl,
    executable = True,
    attrs = {
        # The table's file of arguments (`_signoff_table_arguments`), with
        # the reports and listings that it names in its runfiles.
        "arguments": attr.label(mandatory = True),
        # The binary's own label, which the table's first line names.
        "target": attr.string(mandatory = True),
        "_table": attr.label(
            default = "//ledare/signoff/table:signoff_table",
            executable = True,
            cfg = "target",
        ),
    },
    doc = "A table's binary: the crate's, on the table's file of arguments, " +
          "with the arguments that it is given after them (`--output`).",
)

def _consistency_impl(ctx):
    consistency = ctx.attr._consistency[DefaultInfo].files_to_run.executable
    table = ctx.attr.table[DefaultInfo].files_to_run.executable
    args = [
        "--target=" + ctx.attr.target,
        "--table=" + _rlocationpath(ctx, table),
        "--arguments=" + _rlocationpath(ctx, _one(ctx, ctx.attr.arguments, "arguments")),
    ]
    script = ctx.actions.declare_file(ctx.label.name + ".sh")
    ctx.actions.write(
        script,
        "#!/bin/sh\n%sexec \"$RUNFILES_DIR/\"%s %s\n" % (
            _RUNFILES,
            _quoted(_rlocationpath(ctx, consistency)),
            " ".join([_quoted(arg) for arg in args]),
        ),
        is_executable = True,
    )
    runfiles = ctx.runfiles(files = [consistency, table])
    return [DefaultInfo(
        executable = script,
        runfiles = runfiles.merge_all([
            target[DefaultInfo].default_runfiles
            for target in (ctx.attr._consistency, ctx.attr.table, ctx.attr.arguments)
        ]),
    )]

signoff_table_consistency_test = rule(
    implementation = _consistency_impl,
    test = True,
    attrs = {
        # The table's file of arguments, which the program composes the
        # table of in its own process.
        "arguments": attr.label(mandatory = True),
        # The table's binary (`signoff_table_binary`), which it runs.
        "table": attr.label(mandatory = True, executable = True, cfg = "target"),
        # The binary's label, which the table's first line names.
        "target": attr.string(mandatory = True),
        "_consistency": attr.label(
            default = "//ledare/signoff/table:consistency",
            executable = True,
            cfg = "target",
        ),
    },
    doc = "The consistency test of a table: its binary's markdown and data " +
          "the crate's table, and the data's words its structure's " +
          "(consistency_main.rs).",
)
