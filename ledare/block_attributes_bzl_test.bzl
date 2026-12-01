# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Unit tests of block_attributes.bzl: what a block's or a variant's BUILD
file fails to load with, of its attributes keyed by process and of a
parent's `children`. A BUILD file that fails to load can't be a test's
target, so they call the functions, as layout_file_bzl_test.bzl calls
layout_file.bzl's."""

load("@bazel_skylib//lib:unittest.bzl", "asserts", "unittest")
load("//ledare/pdk:pdks.bzl", "PDKS")
load(":block_attributes.bzl", "children_problem", "layout_golden_problem", "processes_of")

visibility(["//ledare/..."])

# Two of Ledare's PDKs, which the tests key attributes by.
_FIRST = PDKS[0]
_SECOND = PDKS[1]

def _attributes(parameters_files = {}, parameters = {}, requirements_files = {}, requirements = {}):
    """A target's attributes keyed by process, as the macros pass them."""
    return {
        "parameters": parameters,
        "parameters_files": parameters_files,
        "requirements": requirements,
        "requirements_files": requirements_files,
    }

def _refused(env, attributes, problem, variant = False):
    """Asserts that `attributes` are refused with `problem`, and no processes."""
    found = processes_of("x", attributes, variant = variant)
    asserts.equals(env, problem, found.problem)
    asserts.equals(env, [], found.processes, "%r leaves no processes" % (problem,))

def _block_processes_impl(ctx):
    """A block's processes, from its parameters alone.

    The keys of `parameters_files`, then of `parameters`, each once; its
    requirements' add none.
    """
    env = unittest.begin(ctx)
    for attributes, processes in [
        (_attributes(parameters_files = {_FIRST: "x.txtpb"}), [_FIRST]),
        (_attributes(parameters = {_SECOND: {}}), [_SECOND]),
        (_attributes(parameters_files = {_SECOND: "x.txtpb"}, parameters = {_FIRST: {}, _SECOND: {"a": 1}}), [_SECOND, _FIRST]),
        (_attributes(parameters_files = {_SECOND: "x.txtpb"}, parameters = {_FIRST: {}}), [_SECOND, _FIRST]),
        (_attributes(parameters_files = {_FIRST: "x.txtpb"}, requirements_files = {_SECOND: "r.txtpb"}, requirements = {_SECOND: {}}), [_FIRST]),
    ]:
        found = processes_of("x", attributes)
        asserts.equals(env, None, found.problem, "%r is well formed" % (attributes,))
        asserts.equals(env, processes, found.processes, "the processes of %r" % (attributes,))
    _refused(env, _attributes(), "x has no parameters on any PDK: parameters_files and parameters are empty")
    _refused(env, _attributes(requirements = {_FIRST: {}}), "x has no parameters on any PDK: parameters_files and parameters are empty")
    return unittest.end(env)

_block_processes_test = unittest.make(_block_processes_impl)

def _variant_processes_impl(ctx):
    """A variant's processes: the keys of all four, in their order, each once."""
    env = unittest.begin(ctx)
    for attributes, processes in [
        (_attributes(requirements = {_SECOND: {}}), [_SECOND]),
        (_attributes(requirements_files = {_SECOND: "r.txtpb"}, parameters = {_FIRST: {}}), [_FIRST, _SECOND]),
        (_attributes(parameters_files = {_SECOND: "x.txtpb"}, requirements = {_FIRST: {}, _SECOND: {}}), [_SECOND, _FIRST]),
        # Each attribute before the next, so that each pair's PDKs come in
        # the order of the attributes, not of the pair swapped.
        (_attributes(parameters_files = {_SECOND: "x.txtpb"}, parameters = {_FIRST: {}}), [_SECOND, _FIRST]),
        (_attributes(parameters = {_SECOND: {}}, requirements_files = {_FIRST: "r.txtpb"}), [_SECOND, _FIRST]),
        (_attributes(requirements_files = {_SECOND: "r.txtpb"}, requirements = {_FIRST: {}}), [_SECOND, _FIRST]),
    ]:
        found = processes_of("x", attributes, variant = True)
        asserts.equals(env, None, found.problem, "%r is well formed" % (attributes,))
        asserts.equals(env, processes, found.processes, "the processes of %r" % (attributes,))
    _refused(
        env,
        _attributes(),
        "x names no process: a variant's processes are the keys of its parameters_files, parameters, requirements_files and requirements, where {} keeps a process as its block has it",
        variant = True,
    )
    return unittest.end(env)

_variant_processes_test = unittest.make(_variant_processes_impl)

def _values_impl(ctx):
    """`parameters` and `requirements` are dicts from a PDK to a dict."""
    env = unittest.begin(ctx)
    for variant in (False, True):
        _refused(
            env,
            _attributes(parameters_files = {_FIRST: "x.txtpb"}, parameters = [_FIRST]),
            "parameters: x's parameters is a list, not a dict from PDK name to a dict of values",
            variant = variant,
        )
        _refused(
            env,
            _attributes(parameters_files = {_FIRST: "x.txtpb"}, requirements = "r"),
            "requirements: x's requirements is a string, not a dict from PDK name to a dict of values",
            variant = variant,
        )
        _refused(
            env,
            _attributes(parameters = {_FIRST: [("a", 1)]}),
            "parameters: x's parameters on %s is a list, not a dict of values" % _FIRST,
            variant = variant,
        )
        _refused(
            env,
            _attributes(parameters = {_FIRST: {}}, requirements = {_FIRST: None}),
            "requirements: x's requirements on %s is a NoneType, not a dict of values" % _FIRST,
            variant = variant,
        )

    # The parameters are checked before the requirements, and the first
    # problem is the one given, as the macro fails with it.
    _refused(
        env,
        _attributes(parameters = {_FIRST: 1}, requirements = []),
        "parameters: x's parameters on %s is a int, not a dict of values" % _FIRST,
    )
    return unittest.end(env)

_values_test = unittest.make(_values_impl)

def _pdks_impl(ctx):
    """Every key of the four is a PDK of Ledare's.

    So a misspelled one isn't a process of its own.
    """
    env = unittest.begin(ctx)
    pdks = ", ".join(PDKS)
    for attribute in ("parameters_files", "parameters", "requirements_files", "requirements"):
        value = {} if attribute in ("parameters", "requirements") else "x.txtpb"
        attributes = _attributes(parameters_files = {_FIRST: "x.txtpb"})
        attributes[attribute] = {"nonesuch": value}
        for variant in (False, True):
            _refused(
                env,
                attributes,
                "%s: x names nonesuch, which isn't a PDK of Ledare's (%s; ledare/pdk/pdks.bzl)" % (attribute, pdks),
                variant = variant,
            )

    # Of two attributes that name PDKs that aren't Ledare's, the first in
    # the order in which the macros pass them is the one given, as the
    # macro fails with it; of two keys of one attribute, its first.
    for variant in (False, True):
        _refused(
            env,
            _attributes(parameters = {"nonesuch_a": {}}, parameters_files = {"nonesuch_b": "x.txtpb"}),
            "parameters: x names nonesuch_a, which isn't a PDK of Ledare's (%s; ledare/pdk/pdks.bzl)" % pdks,
            variant = variant,
        )
        _refused(
            env,
            _attributes(parameters_files = {_FIRST: "x.txtpb", "nonesuch_a": "y.txtpb"}, requirements_files = {"nonesuch_b": "r.txtpb"}),
            "parameters_files: x names nonesuch_a, which isn't a PDK of Ledare's (%s; ledare/pdk/pdks.bzl)" % pdks,
            variant = variant,
        )
        _refused(
            env,
            _attributes(parameters_files = {_FIRST: "x.txtpb"}, requirements = {"nonesuch_a": {}, "nonesuch_c": {}}, requirements_files = {"nonesuch_b": "r.txtpb"}),
            "requirements: x names nonesuch_a, which isn't a PDK of Ledare's (%s; ledare/pdk/pdks.bzl)" % pdks,
            variant = variant,
        )
    return unittest.end(env)

_pdks_test = unittest.make(_pdks_impl)

def _children_impl(ctx):
    """A parent's `children` maps a field to a target, one target a field."""
    env = unittest.begin(ctx)
    for children in ({}, {"stage": ":inverter"}, {"first": "//blocks/inverter", "second": ":inverter_x3"}):
        asserts.equals(env, None, children_problem("x", children), "%r is well formed" % (children,))
    asserts.equals(
        env,
        "children: x's children is a list, not a dict from a field of its parameters to a block's target",
        children_problem("x", [":inverter"]),
    )
    asserts.equals(
        env,
        "children: x's children is a string, not a dict from a field of its parameters to a block's target",
        children_problem("x", ":inverter"),
    )
    asserts.equals(
        env,
        "children: x's children maps \"stage\" to [\":inverter\", \":inverter_x3\"]: a field of its parameters, a message, is filled in by one block's target, its label",
        children_problem("x", {"stage": [":inverter", ":inverter_x3"]}),
    )
    asserts.equals(
        env,
        "children: x's children maps 1 to \":inverter\": a field of its parameters, a message, is filled in by one block's target, its label",
        children_problem("x", {1: ":inverter"}),
    )

    # The first such entry is the one given, as the macro fails with it.
    asserts.equals(
        env,
        "children: x's children maps \"first\" to None: a field of its parameters, a message, is filled in by one block's target, its label",
        children_problem("x", {"first": None, "second": 2}),
    )

    # Every entry is checked, not the first alone.
    asserts.equals(
        env,
        "children: x's children maps \"second\" to 2: a field of its parameters, a message, is filled in by one block's target, its label",
        children_problem("x", {"first": ":inverter", "second": 2, "third": None}),
    )
    return unittest.end(env)

_children_test = unittest.make(_children_impl)

def _layout_golden_impl(ctx):
    """`layout_golden` is optional; `golden_spdx` requires `layout_golden`."""
    env = unittest.begin(ctx)
    for variant in (False, True):
        asserts.equals(env, None, layout_golden_problem("x", False, None, None, variant = variant))
        asserts.equals(env, None, layout_golden_problem("x", True, None, None, variant = variant))
        asserts.equals(env, None, layout_golden_problem("x", True, "x_layout_golden.txtpb", None, variant = variant))
        asserts.equals(env, None, layout_golden_problem("x", True, "golden/x_layout_golden.txtpb", "//tools/lint:gpl_3_golden_spdx", variant = variant))
        for bad in (
            "",
            True,
            "golden/*.txtpb",
            "golden/x_?.txtpb",
            "golden/[ab].txtpb",
            ":x_layout_golden.txtpb",
            "/x_layout_golden.txtpb",
            "golden/",
            "golden//x.txtpb",
            "./x_layout_golden.txtpb",
            "../x_layout_golden.txtpb",
            "golden/../x_layout_golden.txtpb",
        ):
            asserts.equals(
                env,
                "layout_golden: x's layout_golden is %r, not a relative golden file path within its package (e.g. \"x_layout_golden.txtpb\")" % (bad,),
                layout_golden_problem("x", True, bad, None, variant = variant),
            )
        asserts.equals(
            env,
            "golden_spdx: x has no layout golden to write a notice into",
            layout_golden_problem("x", False, None, "//tools/lint:gpl_3_golden_spdx", variant = variant),
        )
        asserts.equals(
            env,
            "golden_spdx: x sets golden_spdx without layout_golden; set `layout_golden = \"x_layout_golden.txtpb\"` to pin a layout golden, or omit golden_spdx",
            layout_golden_problem("x", True, None, "//tools/lint:gpl_3_golden_spdx", variant = variant),
        )
    asserts.equals(
        env,
        "layout_golden: x has no layout, whose golden this would be",
        layout_golden_problem("x", False, "x_layout_golden.txtpb", None, variant = False),
    )
    asserts.equals(
        env,
        "layout_golden: x states has_layout = False, so it has no layout, whose layout_golden this would be",
        layout_golden_problem("x", False, "x_layout_golden.txtpb", None, variant = True),
    )
    return unittest.end(env)

_layout_golden_test = unittest.make(_layout_golden_impl)

def block_attributes_bzl_test_suite(name):
    """The tests of block_attributes.bzl, `<name>_<case>` each, and `name`, a suite.

    Args:
      name: The suite's name, which each test's starts with.
    """
    tests = {
        "block_processes": _block_processes_test,
        "children": _children_test,
        "layout_golden": _layout_golden_test,
        "pdks": _pdks_test,
        "values": _values_test,
        "variant_processes": _variant_processes_test,
    }
    for case, test in tests.items():
        test(name = "%s_%s" % (name, case))
    native.test_suite(
        name = name,
        tests = [":%s_%s" % (name, case) for case in tests],
    )
