"""The guard of stick/cases' exception to the layering: its tests run the
drawing program as a process, a test-only data dependency
(`//ledare/layout/draw:draw_for_tests`), and nothing of the package depends
on anything else of ledare/layout/draw, through any attribute, a static
link and a build's tool among them (proposals/layout_in_rust.md, "Its
rules", 4). The one way through that it allows is the documented one:
ledare/layout's core extension, which links two of draw/'s crates,
`draw_state` and `finish_order`, for the Python `Layout`'s own state and
`finish`'s order (step 8's text), and which it holds to those two."""

visibility("private")

_DRAW = "ledare/layout/draw"

_PROGRAM = "//ledare/layout/draw:draw_for_tests"

_EXTENSION = "//ledare/layout:core_extension"

# The crates of draw/'s that the core extension links, which the guard
# allows through it alone.
_EXTENSION_LINKS = [
    "//ledare/layout/draw:draw_state_rust",
    "//ledare/layout/draw:finish_order_rust",
]

def _name(label):
    return "//%s:%s" % (label.package, label.name) if not label.repo_name else str(label)

def _in_draw(label):
    return not label.repo_name and (label.package == _DRAW or label.package.startswith(_DRAW + "/"))

def _targets(value):
    """The targets in an attribute's value, a target or a list or dict."""
    if type(value) == "Target":
        return [value]
    if type(value) == "list":
        return [item for item in value if type(item) == "Target"]
    if type(value) == "dict":
        return [item for item in value.keys() + value.values() if type(item) == "Target"]
    return []

_DrawReachedInfo = provider(
    doc = "The targets of ledare/layout/draw that a target depends on, through any attribute, but through the core extension (`_reached`).",
    fields = {"reached": "A depset of their names."},
)

def _reached_impl(_target, ctx):
    found = []
    transitive = []
    for attribute in dir(ctx.rule.attr):
        for dependency in _targets(getattr(ctx.rule.attr, attribute)):
            name = _name(dependency.label)
            if name == _EXTENSION:
                # The documented way through, which `extension` holds.
                continue
            if _in_draw(dependency.label):
                found.append(name)
            elif _DrawReachedInfo in dependency:
                transitive.append(dependency[_DrawReachedInfo].reached)
    return [_DrawReachedInfo(reached = depset(found, transitive = transitive))]

# Follows every attribute, the implicit ones too, which hold the programs of
# the rules' actions (their executables and tools), and through a generated
# file to the rule that generates it, as dependency_test.bzl's aspects do,
# and collects the targets of draw/ that a target depends on, stopping at
# each: what a target links statically, what a build's tool carries and what
# a test runs, which runfiles alone don't all show.
_reached = aspect(
    implementation = _reached_impl,
    attr_aspects = ["*"],
    apply_to_generating_rules = True,
)

def _draw_dependency_test_impl(ctx):
    problems = []
    for target in ctx.attr.others:
        found = sorted(target[_DrawReachedInfo].reached.to_list())
        if found:
            problems.append("%s, which isn't a test, depends on %s" % (_name(target.label), ", ".join(found)))
    runs = 0
    for target in ctx.attr.tests:
        found = sorted(target[_DrawReachedInfo].reached.to_list())
        runs += 1 if _PROGRAM in found else 0
        others = [name for name in found if name != _PROGRAM]
        if others:
            problems.append("%s depends on %s, past the drawing program that it may run" % (_name(target.label), ", ".join(others)))
    if not runs:
        problems.append("no test of the package depends on %s, so the test can't tell" % _PROGRAM)
    linked = sorted(ctx.attr.extension[_DrawReachedInfo].reached.to_list())
    past = [name for name in linked if name not in _EXTENSION_LINKS]
    if past:
        problems.append("%s links %s of ledare/layout/draw, past the two crates that the exception names" % (_EXTENSION, ", ".join(past)))
    short = [name for name in _EXTENSION_LINKS if name not in linked]
    if short:
        problems.append("%s doesn't link %s, which the exception names, so the exception is stale" % (_EXTENSION, ", ".join(short)))
    script = ctx.actions.declare_file(ctx.label.name + ".sh")
    lines = ["#!/bin/sh"]
    for problem in problems:
        lines.append("echo '%s' >&2" % problem.replace("'", "'\\''"))
    if problems:
        lines.append("echo '%s' >&2" % ctx.attr.why.replace("'", "'\\''"))
    lines.append("exit %d" % (1 if problems else 0))
    ctx.actions.write(script, "\n".join(lines) + "\n", is_executable = True)
    return [DefaultInfo(executable = script)]

# Passes when no target of `others` depends on a target of ledare/layout/draw
# and each of `tests` on `draw_for_tests` alone, at least one of them on it,
# through any attribute (`_reached`), and the core extension, the one way
# through, links draw/'s two crates that the exception names, both and no
# other. The verdict is taken at analysis: nothing of the targets is built.
_draw_dependency_test = rule(
    implementation = _draw_dependency_test_impl,
    attrs = {
        "extension": attr.label(default = Label(_EXTENSION), aspects = [_reached]),
        "others": attr.label_list(aspects = [_reached]),
        "tests": attr.label_list(aspects = [_reached]),
        "why": attr.string(),
    },
    test = True,
)

def draw_dependency_tests(name):
    """The package's targets, as defined so far, held to the exception.

    Called last in the BUILD file, so that every target of the package is
    among those that it reads, but its test suites, which only name their
    tests, each held itself.

    Args:
      name: The test's name.
    """
    rules = [r for r in native.existing_rules().values() if r["kind"] != "test_suite"]
    _draw_dependency_test(
        name = name,
        size = "small",
        others = sorted([":" + r["name"] for r in rules if not r["kind"].endswith("_test")]),
        tests = sorted([":" + r["name"] for r in rules if r["kind"].endswith("_test")]),
        why = "stick/cases' tests may run the drawing program as a process, a test-only data dependency (//ledare/layout/draw:draw_for_tests), but nothing of the package links or carries anything else of ledare/layout/draw, through any attribute; its one way through is the core extension's two crates (proposals/layout_in_rust.md, \"Its rules\", 4)",
    )
