# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Unit tests of block_attributes.bzl: what a block's or a variant's BUILD
file fails to load with, of its attributes that name processes and of its
golden, and how its messages write a label. A BUILD file that fails to load
can't be a test's target, so they call the functions, as
layout_file_bzl_test.bzl calls layout_file.bzl's."""

load("@bazel_skylib//lib:unittest.bzl", "asserts", "unittest")
load(":block_attributes.bzl", "child_forms_problem", "layout_golden_problem", "library_name_problem", "pex_of", "pex_problem", "processes_of", "written")

visibility(["//ledare/..."])

# Two short PDK names for testing block attribute validation.
_FIRST = "pdk_a"
_SECOND = "pdk_b"
_PDKS = [_FIRST, _SECOND]

# The target whose attributes are checked, of the calling package, as the
# macros give its label.
_HERE = Label("//blocks/x:x")

def _attributes(parameters_files = {}, requirements_files = {}, processes = []):
    """A target's attributes that name processes, as the macros pass them."""
    return {
        "parameters_files": parameters_files,
        "processes": processes,
        "requirements_files": requirements_files,
    }

def _refused(env, attributes, problem, pdks = _PDKS, variant = False):
    """Asserts that `attributes` are refused with `problem`, and no processes."""
    found = processes_of("x", attributes, pdks = pdks, variant = variant)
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
        found = processes_of("x", attributes, pdks = _PDKS)
        asserts.equals(env, None, found.problem, "%r is well formed" % (attributes,))
        asserts.equals(env, processes, found.processes, "the processes of %r" % (attributes,))
    _refused(env, _attributes(), "x has no parameters on any PDK: parameters_files and processes are empty")
    _refused(env, _attributes(requirements_files = {_FIRST: "r.txtpb"}), "x has no parameters on any PDK: parameters_files and processes are empty")
    _refused(env, _attributes(parameters_files = {_FIRST: "x.txtpb"}), "pdks: x has no PDKs: pass `pdks = PDKS`, mapping each PDK's short name to its `ledare_pdk` target", pdks = {})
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
    """`processes` names the PDKs on which the target states no file, each once."""
    env = unittest.begin(ctx)
    for variant in (False, True):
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
    """Every key of a block's files and every one of its `processes` is a key of `pdks`.

    So a misspelled one isn't a process of its own. A variant doesn't take
    `pdks`: its names are checked at analysis against its base block's facts,
    except blank or untrimmed names which are refused here.
    """
    env = unittest.begin(ctx)
    pdks = ", ".join(sorted(_PDKS))
    for attribute in ("parameters_files", "requirements_files", "processes"):
        attributes = _attributes(parameters_files = {_FIRST: "x.txtpb"})
        attributes[attribute] = ["nonesuch"] if attribute == "processes" else {"nonesuch": "x.txtpb"}
        _refused(
            env,
            attributes,
            "%s: x names nonesuch, which isn't a key of its pdks (%s)" % (attribute, pdks),
            variant = False,
        )

    # Of two attributes that name PDKs that aren't in `pdks`, the first in
    # the order in which the macros pass them is the one given, as the
    # macro fails with it; of two keys of one attribute, its first.
    _refused(
        env,
        _attributes(processes = ["nonesuch_a"], parameters_files = {"nonesuch_b": "x.txtpb"}),
        "parameters_files: x names nonesuch_b, which isn't a key of its pdks (%s)" % pdks,
        variant = False,
    )
    _refused(
        env,
        _attributes(parameters_files = {_FIRST: "x.txtpb", "nonesuch_a": "y.txtpb"}, requirements_files = {"nonesuch_b": "r.txtpb"}),
        "parameters_files: x names nonesuch_a, which isn't a key of its pdks (%s)" % pdks,
        variant = False,
    )
    _refused(
        env,
        _attributes(parameters_files = {_FIRST: "x.txtpb"}, processes = ["nonesuch_a", "nonesuch_c"], requirements_files = {"nonesuch_b": "r.txtpb"}),
        "requirements_files: x names nonesuch_b, which isn't a key of its pdks (%s)" % pdks,
        variant = False,
    )

    # Variants accept arbitrary trimmed names at loading time (checked at
    # analysis against the base block's facts), and refuse blank/untrimmed ones.
    found = processes_of("x", _attributes(parameters_files = {"custom_pdk": "x.txtpb"}), variant = True)
    asserts.equals(env, None, found.problem)
    asserts.equals(env, ["custom_pdk"], found.processes)
    _refused(
        env,
        _attributes(parameters_files = {" bad ": "x.txtpb"}),
        "parameters_files: x has a blank or untrimmed PDK name \" bad \"",
        variant = True,
    )
    return unittest.end(env)

_pdks_test = unittest.make(_pdks_impl)

def _written_impl(ctx):
    """A label is written as the calling package's BUILD file writes it."""
    env = unittest.begin(ctx)
    for label, file, text in [
        # A file of the package by its name, in a directory too, and a
        # target of it as `:name`.
        (Label("//blocks/x:x.stk"), True, "x.stk"),
        (Label("//blocks/x:golden/x_layout_golden.txtpb"), True, "golden/x_layout_golden.txtpb"),
        (Label("//blocks/x:x_shared_exceptions"), False, ":x_shared_exceptions"),
        # Another package's by its label, file or not.
        (Label("//blocks/y:y.schi"), True, "//blocks/y:y.schi"),
        (Label("//blocks/x/sub:x.stk"), True, "//blocks/x/sub:x.stk"),
        (Label("//blocks/y"), False, "//blocks/y:y"),
    ]:
        asserts.equals(env, text, written(label, _HERE, file = file))
    return unittest.end(env)

_written_test = unittest.make(_written_impl)

def _layout_golden_impl(ctx):
    """`layout_golden` is optional, a file of the package; `golden_spdx` requires `layout_golden`."""
    env = unittest.begin(ctx)
    spdx = Label("//tools/lint:gpl_3_golden_spdx")
    golden = Label("//blocks/x:x_layout_golden.txtpb")
    for variant in (False, True):
        asserts.equals(env, None, layout_golden_problem("x", False, None, None, _HERE, variant = variant))
        asserts.equals(env, None, layout_golden_problem("x", True, None, None, _HERE, variant = variant))
        asserts.equals(env, None, layout_golden_problem("x", True, golden, None, _HERE, variant = variant))
        asserts.equals(env, None, layout_golden_problem("x", True, Label("//blocks/x:golden/x_layout_golden.txtpb"), spdx, _HERE, variant = variant))

        # A file of another package, which `--update` doesn't write.
        for bad, text in [
            (Label("//blocks/y:x_layout_golden.txtpb"), "//blocks/y:x_layout_golden.txtpb"),
            (Label("//blocks/x/golden:x_layout_golden.txtpb"), "//blocks/x/golden:x_layout_golden.txtpb"),
        ]:
            asserts.equals(
                env,
                "layout_golden: x's layout_golden is %r, not a golden file of its package (e.g. \"x_layout_golden.txtpb\"), which `--update` writes" % text,
                layout_golden_problem("x", True, bad, None, _HERE, variant = variant),
            )

        # A name with a glob's characters, which Bazel takes as a label's.
        for bad, wild in [
            ("x[*?].txtpb", "`*` and `?` and `[`"),
            ("golden/*.txtpb", "`*`"),
            ("golden/x_?.txtpb", "`?`"),
            ("golden/[ab].txtpb", "`[`"),
        ]:
            asserts.equals(
                env,
                "layout_golden: x's layout_golden is %r, whose name has %s, which a glob reads as a pattern: name its golden file plainly (e.g. \"x_layout_golden.txtpb\")" % (bad, wild),
                layout_golden_problem("x", True, _HERE.same_package_label(bad), None, _HERE, variant = variant),
            )
        asserts.equals(
            env,
            "golden_spdx: x has no layout golden to write a notice into",
            layout_golden_problem("x", False, None, spdx, _HERE, variant = variant),
        )
        asserts.equals(
            env,
            "golden_spdx: x sets golden_spdx without layout_golden; set `layout_golden = \"x_layout_golden.txtpb\"` to pin a layout golden, or omit golden_spdx",
            layout_golden_problem("x", True, None, spdx, _HERE, variant = variant),
        )
    asserts.equals(
        env,
        "layout_golden: x has no layout, whose golden this would be",
        layout_golden_problem("x", False, golden, None, _HERE, variant = False),
    )
    asserts.equals(
        env,
        "layout_golden: x states layout = False, so it has no layout, whose layout_golden this would be",
        layout_golden_problem("x", False, golden, None, _HERE, variant = True),
    )
    return unittest.end(env)

_layout_golden_test = unittest.make(_layout_golden_impl)

def _pex_impl(ctx):
    """A target has a level of extracted wiring that its layout allows, all of it by default."""
    env = unittest.begin(ctx)
    for has_layout, pex, expected in [
        (True, None, "full"),
        (True, "", "full"),
        (True, "full", "full"),
        (True, "reduced", "reduced"),
        (True, "aggressively_reduced", "aggressively_reduced"),
        (False, "", "none"),
        (False, "none", "none"),
    ]:
        asserts.equals(env, None, pex_problem("x", has_layout, pex))
        asserts.equals(env, expected, pex_of(has_layout, pex))
    asserts.equals(
        env,
        "pex: x states \"extracted\", which isn't one of \"full\", \"reduced\", \"aggressively_reduced\", \"none\"",
        pex_problem("x", True, "extracted"),
    )
    for pex in ["full", "reduced", "aggressively_reduced"]:
        asserts.true(env, "it has no layout to extract" in pex_problem("x", False, pex))
    asserts.true(env, "a block by leaving `layout` out and a variant by `layout = False`" in pex_problem("x", True, "none"))
    return unittest.end(env)

_pex_test = unittest.make(_pex_impl)

def _child_forms_impl(ctx):
    """`child_forms` is valid only on a layoutless variant, with known non-reduced forms."""
    env = unittest.begin(ctx)
    asserts.equals(env, None, child_forms_problem("v", True, None))
    asserts.equals(env, None, child_forms_problem("v", False, None))
    asserts.equals(env, None, child_forms_problem("v", False, {}))
    asserts.equals(env, None, child_forms_problem("v", False, {"first": "extracted"}))
    asserts.equals(env, None, child_forms_problem("v", False, {"first": "schematic"}))

    asserts.equals(
        env,
        "child_forms: v has a layout (`layout = True`), so it cannot state child_forms: state `layout = False` on a variant that simulates children in stated forms",
        child_forms_problem("v", True, {"first": "extracted"}),
    )
    asserts.equals(
        env,
        "child_forms: v has a layout (`layout = True`), so it cannot state child_forms: state `layout = False` on a variant that simulates children in stated forms",
        child_forms_problem("v", True, {}),
    )
    asserts.equals(
        env,
        "child_forms: v has a blank or untrimmed child field \"\"",
        child_forms_problem("v", False, {"": "extracted"}),
    )
    asserts.equals(
        env,
        "child_forms: v has a blank or untrimmed child field \" first \"",
        child_forms_problem("v", False, {" first ": "extracted"}),
    )
    asserts.equals(
        env,
        "child_forms: v states form \"postlayout\" for child `first`, which isn't one of \"extracted\", \"reduced\", \"schematic\"",
        child_forms_problem("v", False, {"first": "postlayout"}),
    )
    asserts.equals(
        env,
        "child_forms: v states form \"reduced\" for child `first`, which isn't implemented yet",
        child_forms_problem("v", False, {"first": "reduced"}),
    )
    return unittest.end(env)

_child_forms_test = unittest.make(_child_forms_impl)

def _library_name_impl(ctx):
    """A name that ends in `_library`, an unfinished target's library's, is refused.

    Not one that merely holds the word, nor `library` alone, whose look
    finds its targets under its whole name.
    """
    env = unittest.begin(ctx)
    for name in ["x", "library", "libraries", "library_x", "x_libraryish", "x_library_wide"]:
        asserts.equals(env, None, library_name_problem(name), "%s is a block's name" % name)
    asserts.equals(
        env,
        "x_library: a block's or a variant's name doesn't end in `_library`, which names the library of an unfinished target, whose checks are under its name without the suffix, `x`: name it otherwise",
        library_name_problem("x_library"),
    )
    asserts.equals(
        env,
        "x_wide_library: a block's or a variant's name doesn't end in `_library`, which names the library of an unfinished target, whose checks are under its name without the suffix, `x_wide`: name it otherwise",
        library_name_problem("x_wide_library"),
    )
    return unittest.end(env)

_library_name_test = unittest.make(_library_name_impl)

def block_attributes_bzl_test_suite(name):
    """The tests of block_attributes.bzl, `<name>_<case>` each, and `name`, a suite.

    Args:
      name: The suite's name, which each test's starts with.
    """
    tests = {
        "block_processes": _block_processes_test,
        "child_forms": _child_forms_test,
        "layout_golden": _layout_golden_test,
        "library_name": _library_name_test,
        "pdks": _pdks_test,
        "pex": _pex_test,
        "stated": _stated_test,
        "variant_processes": _variant_processes_test,
        "written": _written_test,
    }
    for case, test in tests.items():
        test(name = "%s_%s" % (name, case))
    native.test_suite(
        name = name,
        tests = [":%s_%s" % (name, case) for case in tests],
    )
