# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Unit tests of script.bzl's `schematic_problems`: what a block's BUILD
file fails to load with, of how it states its schematic, beyond the types
that Bazel checks of the macro's attributes. A BUILD file that
fails to load can't be a test's target, so they call the function, as
listing_bzl_test.bzl calls listing.bzl's."""

load("@bazel_skylib//lib:unittest.bzl", "asserts", "unittest")
load("//ledare:internal.bzl", "INTERNAL")
load(":script.bzl", "schematic_problems")

visibility(INTERNAL)

# The block, of the calling package, as the macro gives its label.
_HERE = Label("//blocks/cdac:cdac")

def _at(text):
    """The Label of `text` as a BUILD file of `_HERE`'s package writes it."""
    return Label(text) if text.startswith("//") else _HERE.same_package_label(text.removeprefix(":"))

def _problems(schematic = None, parameters_message = ""):
    return schematic_problems("cdac", _at(schematic) if schematic else None, parameters_message, _HERE)

def _one(env, problems, *parts):
    """Asserts that `problems` is one, holding each of `parts`."""
    asserts.equals(env, 1, len(problems), "%r is one problem" % (problems,))
    for part in parts:
        asserts.true(env, part in problems[0], "%r says %r" % (problems, part))

def _well_formed_impl(ctx):
    env = unittest.begin(ctx)

    # Any file label for a script or drawn schematic, of the package, a
    # directory of it or another package, with its parameters' message, of
    # any name: the build writes no module of it, whose name the file's
    # would be.
    for extension in (".schi.star", ".schi"):
        asserts.equals(env, [], _problems(
            schematic = "cdac" + extension,
            parameters_message = "blocks.cdac.CdacParameters",
        ))
        for stem in ("3a", "c-dac", "class", "ScriptGenerator", "CdacParameters"):
            asserts.equals(env, [], _problems(schematic = stem + extension, parameters_message = "blocks.cdac.CdacParameters"))
        for schematic in (
            ":cdac" + extension,
            "sub/cdac" + extension,
            "//:cdac" + extension,
            "//blocks/cdac:cdac" + extension,
            "//blocks/cdac:sub/cdac" + extension,
            "//blocks/other:cdac" + extension,
            "Cdac_2" + extension,
        ):
            asserts.equals(env, [], _problems(schematic = schematic, parameters_message = "x.P"))
    return unittest.end(env)

_well_formed_test = unittest.make(_well_formed_impl)

def _missing_schematic_impl(ctx):
    env = unittest.begin(ctx)
    _one(
        env,
        _problems(),
        "schematic: cdac names no schematic; state a drawn schematic, `schematic = \"cdac.schi\"`, or a script, `schematic = \"cdac.schi.star\"`",
    )
    return unittest.end(env)

_missing_schematic_test = unittest.make(_missing_schematic_impl)

def _script_impl(ctx):
    env = unittest.begin(ctx)

    # A schematic file is a `.schi` or a `.schi.star` file label: a later
    # format is another extension of the same attribute. The message writes
    # the label as the BUILD file does.
    for schematic, text in (
        ("cdac.py", "cdac.py"),
        ("cdac.stk", "cdac.stk"),
        ("cdac.sch", "cdac.sch"),
        ("sub/cdac.py", "sub/cdac.py"),
        (":cdac.py", "cdac.py"),
        ("//blocks/cdac:cdac.py", "cdac.py"),
        ("//blocks/other:cdac.py", "//blocks/other:cdac.py"),
    ):
        _one(
            env,
            _problems(schematic = schematic, parameters_message = "x.P"),
            "schematic: cdac's schematic is %r" % (text,),
            "a drawn schematic, `<name>.schi`, or a script, `<name>.schi.star`",
        )

    # A script names its dialect: a bare `.star` is refused for it, and a
    # procedural layout's name is a layout's.
    _one(
        env,
        _problems(schematic = "cdac.star", parameters_message = "x.P"),
        "schematic: cdac's schematic is \"cdac.star\", but a script names its dialect, so that a reader knows which host runs it: a schematic script is `<name>.schi.star`, as `schematic = \"cdac.schi.star\"`",
    )
    _one(
        env,
        _problems(schematic = "sub/cdac.star", parameters_message = "x.P"),
        "schematic: cdac's schematic is \"sub/cdac.star\", but a script names its dialect, so that a reader knows which host runs it: a schematic script is `<name>.schi.star`, as `schematic = \"sub/cdac.schi.star\"`",
    )
    _one(
        env,
        _problems(schematic = "//blocks/other:cdac.star", parameters_message = "x.P"),
        "schematic: cdac's schematic is \"//blocks/other:cdac.star\", but a script names its dialect, so that a reader knows which host runs it: a schematic script is `<name>.schi.star`, as `schematic = \"//blocks/other:cdac.schi.star\"`",
    )
    _one(
        env,
        _problems(schematic = "cdac.stk.star", parameters_message = "x.P"),
        "schematic: cdac's schematic is \"cdac.stk.star\", a procedural layout by its name, `.stk.star`, which is a block's `layout`",
    )
    _one(
        env,
        _problems(schematic = "//blocks/other:cdac.stk.star", parameters_message = "x.P"),
        "schematic: cdac's schematic is \"//blocks/other:cdac.stk.star\", a procedural layout by its name, `.stk.star`, which is a block's `layout`",
    )

    return unittest.end(env)

_script_test = unittest.make(_script_impl)

def _parameters_message_impl(ctx):
    env = unittest.begin(ctx)
    _one(
        env,
        _problems(schematic = "cdac.schi.star"),
        "parameters_message: cdac's schematic is a script, \"cdac.schi.star\", which names no class of its parameters",
    )
    _one(
        env,
        _problems(schematic = "cdac.schi"),
        "parameters_message: cdac's schematic is a drawn schematic, \"cdac.schi\", which names no class of its parameters",
    )
    return unittest.end(env)

_parameters_message_test = unittest.make(_parameters_message_impl)

def script_bzl_test_suite(name):
    """The tests of script.bzl, `<name>_<case>` each, and `name`, a suite.

    Args:
      name: The suite's name, which each test's starts with.
    """
    tests = {
        "missing_schematic": _missing_schematic_test,
        "parameters_message": _parameters_message_test,
        "script": _script_test,
        "well_formed": _well_formed_test,
    }
    for case, test in tests.items():
        test(name = "%s_%s" % (name, case))
    native.test_suite(
        name = name,
        tests = [":%s_%s" % (name, case) for case in tests],
    )
