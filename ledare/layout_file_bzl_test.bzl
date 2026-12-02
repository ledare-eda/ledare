# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Unit tests of layout_file.bzl's `layout_problem`: what a block's BUILD
file fails to load with, of how it names its layout. A BUILD file that
fails to load can't be a test's target, so they call the function, as
listing_bzl_test.bzl calls listing.bzl's."""

load("@bazel_skylib//lib:unittest.bzl", "asserts", "unittest")
load(":layout_file.bzl", "layout_problem")

visibility(["//ledare/..."])

# The block, of the calling package, as the macro gives its label.
_HERE = Label("//blocks/x:x")

def _at(text):
    """The Label of `text` as a BUILD file of `_HERE`'s package writes it."""
    return Label(text) if text.startswith("//") else _HERE.same_package_label(text.removeprefix(":"))

def _says(env, layout, *parts):
    """Asserts that `layout`, as the BUILD file writes it, is refused, with each of `parts`."""
    problem = layout_problem("x", _at(layout), _HERE)
    asserts.true(env, problem != None, "%r is refused" % (layout,))
    for part in parts:
        asserts.true(env, part in (problem or ""), "%r says %r" % (problem, part))

def _well_formed_impl(ctx):
    env = unittest.begin(ctx)

    # A diagram or a script of the package, however its label is written,
    # or none.
    for layout in ("x.stk", "x.stk.star", "other.stk.star", ":x.stk.star", "//blocks/x:x.stk"):
        asserts.equals(env, None, layout_problem("x", _at(layout), _HERE), "%r is a layout" % (layout,))
    asserts.equals(env, None, layout_problem("x", None, _HERE), "None is no layout")
    return unittest.end(env)

_well_formed_test = unittest.make(_well_formed_impl)

def _dialect_impl(ctx):
    env = unittest.begin(ctx)

    # A script names its dialect: a bare `.star` says none, and its name
    # with the dialect is given.
    _says(
        env,
        "x.star",
        "layout: x's layout is \"x.star\", but a script names its dialect, so that a reader knows which host runs it: a procedural layout is `<name>.stk.star`, as `layout = \"x.stk.star\"`",
    )
    _says(env, "x_layout.star", "as `layout = \"x_layout.stk.star\"`")

    # A schematic script is a block's `schematic`.
    _says(
        env,
        "x.schi.star",
        "layout: x's layout is \"x.schi.star\", a schematic script by its name, `.schi.star`, which is a block's `schematic`; its procedural layout is `<name>.stk.star`, as `layout = \"x.stk.star\"`",
    )
    return unittest.end(env)

_dialect_test = unittest.make(_dialect_impl)

def _other_impl(ctx):
    env = unittest.begin(ctx)

    # Any other file, one of a directory of the package, or one of another
    # package, is no layout.
    for layout in ("x.schi", "x.py", "x.stkstar", "sub/x.stk", "//a:x.stk", "//blocks/x/sub:x.stk", "sub/x.star"):
        _says(
            env,
            layout,
            "layout: x's layout is its stick diagram, a `.stk` file in its package, as `layout = \"x.stk\"`, or its procedural layout, a `.stk.star` file in its package",
            "not %r" % layout,
        )
    return unittest.end(env)

_other_test = unittest.make(_other_impl)

def layout_file_bzl_test_suite(name):
    """The tests of layout_file.bzl, `<name>_<case>` each, and `name`, a suite.

    Args:
      name: The suite's name, which each test's starts with.
    """
    tests = {
        "dialect": _dialect_test,
        "other": _other_test,
        "well_formed": _well_formed_test,
    }
    for case, test in tests.items():
        test(name = "%s_%s" % (name, case))
    native.test_suite(
        name = name,
        tests = [":%s_%s" % (name, case) for case in tests],
    )
