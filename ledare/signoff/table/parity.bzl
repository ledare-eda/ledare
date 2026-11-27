"""The parity test of a sign-off table while table.py and the crate
signoff_table both render it (proposals/signoff_table_in_rust.md, "The
gate"): `_signoff_table` in ledare/ledare.bzl makes one of every table,
`name_signoff_table_parity_test`, which runs the parity program
(parity_main.rs) on the target's two files of arguments. The port's
scaffold, deleted with table.py."""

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

def _impl(ctx):
    parity = ctx.attr._parity[DefaultInfo].files_to_run.executable
    python = ctx.attr.python[DefaultInfo].files_to_run.executable
    rust = ctx.attr._rust[DefaultInfo].files_to_run.executable
    args = [
        "--target=" + ctx.attr.target,
        "--python=" + _rlocationpath(ctx, python),
        "--python-arguments=" + _rlocationpath(ctx, _one(ctx, ctx.attr.python_arguments, "python_arguments")),
        "--rust=" + _rlocationpath(ctx, rust),
        "--rust-arguments=" + _rlocationpath(ctx, _one(ctx, ctx.attr.rust_arguments, "rust_arguments")),
    ]
    script = ctx.actions.declare_file(ctx.label.name + ".sh")
    ctx.actions.write(
        script,
        "#!/bin/sh\nRUNFILES_DIR=\"${RUNFILES_DIR:-${TEST_SRCDIR:?}}\"\nexport RUNFILES_DIR\nexec \"$RUNFILES_DIR/\"%s %s\n" % (
            _quoted(_rlocationpath(ctx, parity)),
            " ".join([_quoted(arg) for arg in args]),
        ),
        is_executable = True,
    )
    runfiles = ctx.runfiles(files = [parity, python, rust])
    return [DefaultInfo(
        executable = script,
        runfiles = runfiles.merge_all([
            target[DefaultInfo].default_runfiles
            for target in (ctx.attr._parity, ctx.attr.python, ctx.attr._rust, ctx.attr.python_arguments, ctx.attr.rust_arguments)
        ]),
    )]

signoff_table_parity_test = rule(
    implementation = _impl,
    test = True,
    attrs = {
        # table.py's binary of the table, and its file of arguments.
        "python": attr.label(mandatory = True, executable = True, cfg = "target"),
        "python_arguments": attr.label(mandatory = True),
        # The Rust table's file of arguments.
        "rust_arguments": attr.label(mandatory = True),
        # The table's binary's label, which the table's first line names.
        "target": attr.string(mandatory = True),
        "_parity": attr.label(
            default = "//ledare/signoff/table:parity",
            executable = True,
            cfg = "target",
        ),
        "_rust": attr.label(
            default = "//ledare/signoff/table:signoff_table",
            executable = True,
            cfg = "target",
        ),
    },
    doc = "The parity test of a table, table.py's against the crate's (parity_main.rs).",
)
