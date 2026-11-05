"""A test that programs don't carry a file in their runfiles, judged when
the build is analysed: what keeps the sign-off file's messages out of the
programs that draw and plan, which `ledare_block` and `ledare_variant`
give every block (`name_signoff_imports_test`), and what keeps heavy
libraries and the PDKs' files out of the programs that don't use them."""

load(":users.bzl", "USERS")

visibility(USERS)

def _name(label):
    return "//%s:%s" % (label.package, label.name) if not label.repo_name else str(label)

def _files(target):
    """A target's own files.

    Args:
      target: The target: a library, a filegroup, a rule.

    Returns:
      Its DefaultInfo's files (a library's sources, a filegroup's files, a
      rule's outputs), and, of a target of another repository, the files of
      its runfiles that are that repository's: a distribution's packages,
      which its library carries as data, each a directory
      (tools/python/rules_python_precompiled_directories.patch).
    """
    files = target[DefaultInfo].files.to_list()
    if target.label.repo_name:
        files += [
            f
            for f in target[DefaultInfo].default_runfiles.files.to_list()
            if f.owner and f.owner.repo_name == target.label.repo_name
        ]
    return files

def _own(targets, allowed):
    """The targets' own files but those of `allowed`.

    Args:
      targets: The targets whose files to take (`_files`).
      allowed: The targets whose files to leave out.

    Returns:
      Each target's files' short paths, by the target's name.
    """
    excluded = {f.short_path: True for target in allowed for f in _files(target)}
    return {
        _name(target.label): {f.short_path: True for f in _files(target) if f.short_path not in excluded}
        for target in targets
    }

def _no_dependency_test_impl(ctx):
    if not ctx.attr.forbidden and not ctx.attr.forbidden_targets:
        fail("%s forbids nothing: give `forbidden` or `forbidden_targets`" % ctx.label)
    owned = _own(ctx.attr.forbidden_targets, ctx.attr.allowed)
    for target, paths in owned.items():
        if not paths:
            fail("%s: %s has no file of its own, but those of `allowed`, so the test can't tell" % (ctx.label, target))
    problems = []
    seen = {}
    for program in ctx.attr.programs:
        carried = {f.short_path: True for f in program[DefaultInfo].default_runfiles.files.to_list()}
        found = sorted([path for path in ctx.attr.forbidden if path in carried])
        found += sorted([
            "%s (%s)" % (target, sorted([path for path in paths if path in carried])[0])
            for target, paths in owned.items()
            if [path for path in paths if path in carried]
        ])
        for item in found:
            seen[item.split(" (")[0]] = True
        if ctx.attr.expected and not found:
            problems.append("%s carries none of %s, so the test can't tell" % (_name(program.label), ", ".join(ctx.attr.forbidden + owned.keys())))
        elif not ctx.attr.expected and found:
            problems.append("%s carries %s in its runfiles" % (_name(program.label), ", ".join(found)))
    if ctx.attr.expected:
        for item in ctx.attr.forbidden + owned.keys():
            if item not in seen:
                problems.append("none of the programs carries %s, so the test can't tell" % item)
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

# Passes when none of `programs` carries, in its runfiles, which is what a
# program can import or read, any of `forbidden`, each a file's short path,
# or any file of `forbidden_targets`' own (a library's sources, a
# filegroup's files, a rule's outputs, a distribution's packages) but those
# of `allowed`, so that a
# program may carry the PDK's Magic setup and nothing else of its tree;
# with `expected`, when every one carries one, and each of them is carried
# by one, so that a test of the test shows that a file of that path exists,
# and that a target's files are what the programs carry, as a rename, or a
# library whose files moved, would otherwise pass every test silently. The
# verdict is taken at analysis, so the test's action is a script of a few
# lines that reruns only when the verdict changes.
no_dependency_test = rule(
    implementation = _no_dependency_test_impl,
    attrs = {
        "allowed": attr.label_list(allow_files = True),
        "expected": attr.bool(),
        "forbidden": attr.string_list(),
        "forbidden_targets": attr.label_list(allow_files = True),
        "programs": attr.label_list(mandatory = True),
        # Why none may carry them, which a failure prints.
        "why": attr.string(),
    },
    test = True,
)
