# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Unit tests of block_attributes.bzl: what a block's or a variant's BUILD
file fails to load with, of its attributes that name processes and of a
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

def _attributes(parameters_files = {}, requirements_files = {}, processes = []):
    """A target's attributes that name processes, as the macros pass them."""
    return {
        "parameters_files": parameters_files,
        "processes": processes,
        "requirements_files": requirements_files,
    }

def _refused(env, attributes, problem, variant = False):
    """Asserts that `attributes` are refused with `problem`, and no processes."""
    found = processes_of("x", attributes, variant = variant)
    asserts.equals(env, problem, found.problem)
    asserts.equals(env, [], found.processes, "%r leaves no processes" % (problem,))

def _block_processes_impl(ctx):
    """A block's processes, from its parameters alone.

    The keys of `parameters_files`, then `processes`, each once; its
    requirements' add none.
    """
    env = unittest.begin(ctx)
    for attributes, processes in [
        (_attributes(parameters_files = {_FIRST: "x.txtpb"}), [_FIRST]),
        (_attributes(processes = [_SECOND]), [_SECOND]),
        (_attributes(parameters_files = {_SECOND: "x.txtpb"}, processes = [_FIRST]), [_SECOND, _FIRST]),
        (_attributes(parameters_files = {_FIRST: "x.txtpb"}, requirements_files = {_SECOND: "r.txtpb"}), [_FIRST]),
        # A process with requirements and no parameters file.
        (_attributes(requirements_files = {_FIRST: "r.txtpb"}, processes = [_FIRST]), [_FIRST]),
    ]:
        found = processes_of("x", attributes)
        asserts.equals(env, None, found.problem, "%r is well formed" % (attributes,))
        asserts.equals(env, processes, found.processes, "the processes of %r" % (attributes,))
    _refused(env, _attributes(), "x has no parameters on any PDK: parameters_files and processes are empty")
    _refused(env, _attributes(requirements_files = {_FIRST: "r.txtpb"}), "x has no parameters on any PDK: parameters_files and processes are empty")
    return unittest.end(env)

_block_processes_test = unittest.make(_block_processes_impl)

def _variant_processes_impl(ctx):
    """A variant's processes: the keys of its files and `processes`, in their order, each once."""
    env = unittest.begin(ctx)
    for attributes, processes in [
        (_attributes(processes = [_SECOND]), [_SECOND]),
        (_attributes(requirements_files = {_SECOND: "r.txtpb"}, processes = [_FIRST]), [_SECOND, _FIRST]),
        (_attributes(parameters_files = {_SECOND: "x.txtpb"}, requirements_files = {_FIRST: "r.txtpb", _SECOND: "r.txtpb"}), [_SECOND, _FIRST]),
        # Each attribute before the next, so that each pair's PDKs come in
        # the order of the attributes, not of the pair swapped.
        (_attributes(parameters_files = {_SECOND: "x.txtpb"}, processes = [_FIRST]), [_SECOND, _FIRST]),
        (_attributes(parameters_files = {_SECOND: "x.txtpb"}, requirements_files = {_FIRST: "r.txtpb"}), [_SECOND, _FIRST]),
    ]:
        found = processes_of("x", attributes, variant = True)
        asserts.equals(env, None, found.problem, "%r is well formed" % (attributes,))
        asserts.equals(env, processes, found.processes, "the processes of %r" % (attributes,))
    _refused(
        env,
        _attributes(),
        "x names no process: a variant's processes are the keys of its parameters_files and requirements_files, and its processes, on which it keeps its block's as they are",
        variant = True,
    )
    return unittest.end(env)

_variant_processes_test = unittest.make(_variant_processes_impl)

def _stated_impl(ctx):
    """`processes` is a list of the PDKs on which the target states no file, each once."""
    env = unittest.begin(ctx)
    for variant in (False, True):
        _refused(
            env,
            _attributes(processes = {_FIRST: {}}),
            "processes: x's processes is a dict, not a list of PDK names",
            variant = variant,
        )
        _refused(
            env,
            _attributes(processes = [_FIRST, _FIRST]),
            "processes: x names %s twice" % _FIRST,
            variant = variant,
        )
        _refused(
            env,
            _attributes(parameters_files = {_FIRST: "x.txtpb"}, processes = [_FIRST]),
            "processes: x names %s, which its parameters_files names: `processes` names the processes on which it states no file" % _FIRST,
            variant = variant,
        )

    # A variant's requirements file is a file on its process; a block's
    # isn't one of its parameters.
    _refused(
        env,
        _attributes(requirements_files = {_FIRST: "r.txtpb"}, processes = [_FIRST]),
        "processes: x names %s, which its requirements_files names: `processes` names the processes on which it states no file" % _FIRST,
        variant = True,
    )
    return unittest.end(env)

_stated_test = unittest.make(_stated_impl)

def _pdks_impl(ctx):
    """Every key of the files and every one of `processes` is a PDK of Ledare's.

    So a misspelled one isn't a process of its own.
    """
    env = unittest.begin(ctx)
    pdks = ", ".join(PDKS)
    for attribute in ("parameters_files", "requirements_files", "processes"):
        attributes = _attributes(parameters_files = {_FIRST: "x.txtpb"})
        attributes[attribute] = ["nonesuch"] if attribute == "processes" else {"nonesuch": "x.txtpb"}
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
            _attributes(processes = ["nonesuch_a"], parameters_files = {"nonesuch_b": "x.txtpb"}),
            "parameters_files: x names nonesuch_b, which isn't a PDK of Ledare's (%s; ledare/pdk/pdks.bzl)" % pdks,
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
            _attributes(parameters_files = {_FIRST: "x.txtpb"}, processes = ["nonesuch_a", "nonesuch_c"], requirements_files = {"nonesuch_b": "r.txtpb"}),
            "requirements_files: x names nonesuch_b, which isn't a PDK of Ledare's (%s; ledare/pdk/pdks.bzl)" % pdks,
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
        "stated": _stated_test,
        "variant_processes": _variant_processes_test,
    }
    for case, test in tests.items():
        test(name = "%s_%s" % (name, case))
    native.test_suite(
        name = name,
        tests = [":%s_%s" % (name, case) for case in tests],
    )
