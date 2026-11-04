"""A test that programs don't carry a file in their runfiles, judged when
the build is analysed: what keeps the sign-off file's messages out of the
programs that draw and plan, which `ledare_block` and `ledare_variant`
give every block (`name_signoff_imports_test`)."""

load(":users.bzl", "USERS")

visibility(USERS)

def _carrying(program, forbidden):
    """The files of `forbidden`, short paths, among `program`'s runfiles."""
    files = program[DefaultInfo].default_runfiles.files.to_list()
    return sorted({f.short_path: True for f in files if f.short_path in forbidden}.keys())

def _name(label):
    return "//%s:%s" % (label.package, label.name)

def _no_dependency_test_impl(ctx):
    forbidden = {path: True for path in ctx.attr.forbidden}
    problems = []
    for program in ctx.attr.programs:
        found = _carrying(program, forbidden)
        if ctx.attr.expected and not found:
            problems.append("%s carries none of %s, so the test can't tell" % (_name(program.label), ", ".join(ctx.attr.forbidden)))
        elif not ctx.attr.expected and found:
            problems.append("%s carries %s in its runfiles" % (_name(program.label), ", ".join(found)))
    script = ctx.actions.declare_file(ctx.label.name + ".sh")
    lines = ["#!/bin/sh"]
    for problem in problems:
        lines.append("echo %s >&2" % _shell_quoted(problem))
    if problems and not ctx.attr.expected:
        lines.append("echo %s >&2" % _shell_quoted(ctx.attr.why))
    lines.append("exit %d" % (1 if problems else 0))
    ctx.actions.write(script, "\n".join(lines) + "\n", is_executable = True)
    return [DefaultInfo(executable = script)]

def _shell_quoted(text):
    return "'" + text.replace("'", "'\\''") + "'"

# Passes when none of `programs` carries any of `forbidden`, each a file's
# short path, in its runfiles, which is what a program can import; with
# `expected`, when every one carries one, so that a test of the test shows
# that a file of that path exists, as a rename would otherwise pass every
# test silently. The verdict is taken at analysis, so the test's action is
# a script of a few lines that reruns only when the verdict changes.
no_dependency_test = rule(
    implementation = _no_dependency_test_impl,
    attrs = {
        "expected": attr.bool(),
        "forbidden": attr.string_list(mandatory = True),
        "programs": attr.label_list(mandatory = True),
        # Why none may carry them, which a failure prints.
        "why": attr.string(),
    },
    test = True,
)
