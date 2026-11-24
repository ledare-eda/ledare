"""Analysis tests of what a block's `name` returns: LedareBlockInfo, and its code."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("@rules_python//python:py_info.bzl", "PyInfo")
load(":block_info.bzl", "LedareBlockInfo")
load(":users.bzl", "USERS")

visibility(USERS)

def _short_paths(files):
    return {pdk: file.short_path for pdk, file in files.items()}

def _block_info_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = target[LedareBlockInfo]
    asserts.equals(env, ctx.attr.block, info.block)
    asserts.equals(
        env,
        {field: "//%s:%s" % (target.label.package, target.label.name) for field, target in ctx.attr.children.items()},
        {field: child.info.block for field, child in info.children.items()},
    )
    for field, child in info.children.items():
        # The child's own LedareBlockInfo, whole, as its target returns it,
        # not a copy of some of its fields.
        asserts.true(
            env,
            field in ctx.attr.children and child.info == ctx.attr.children[field][LedareBlockInfo],
            "%s's child %s holds its target's LedareBlockInfo" % (info.block, field),
        )
        asserts.equals(env, info.processes, [pdk for pdk in info.processes if pdk in child.info.parameters_files], "%s's child %s has parameters on each of its processes" % (info.block, field))
    if ctx.attr.children_cells:
        asserts.equals(
            env,
            ctx.attr.children_cells,
            {field: ["%s=%s" % (pdk, file.short_path) for pdk, file in child.cells.items()] for field, child in info.children.items()},
            "%s's children's cells, which its layout places" % info.block,
        )
    if ctx.attr.children_circuits:
        asserts.equals(
            env,
            ctx.attr.children_circuits,
            {field: ["%s=%s" % (pdk, file.short_path) for pdk, file in child.circuits.items()] for field, child in info.children.items()},
            "%s's children's circuits, which its schematic file reads" % info.block,
        )
    asserts.equals(env, ctx.attr.generator, info.generator)
    asserts.equals(env, ctx.attr.spec, info.spec)
    asserts.equals(env, ctx.attr.layout or None, info.layout)
    asserts.equals(env, ctx.attr.layout_edit or None, info.layout_edit.executable.short_path if info.layout_edit else None, "%s's layout's edit" % info.block)
    asserts.equals(env, ctx.attr.processes, info.processes)
    asserts.equals(env, ctx.attr.parameters_files, _short_paths(info.parameters_files))
    asserts.equals(env, ctx.attr.requirements_files, _short_paths(info.requirements_files))
    if ctx.attr.exceptions:
        asserts.equals(
            env,
            sorted(ctx.attr.exceptions.keys()),
            sorted(info.exceptions.keys()),
            "%s's exception processes" % info.block,
        )
        for pdk, expected_checks in ctx.attr.exceptions.items():
            by_check = info.exceptions.get(pdk, {})
            for item in expected_checks:
                if "=" in item:
                    check, _, expected_path = item.partition("=")
                    asserts.true(env, check in by_check, "%s has %s exception on %s" % (info.block, check, pdk))
                    if check in by_check:
                        asserts.equals(env, expected_path, by_check[check].short_path, "%s's %s exception file on %s" % (info.block, check, pdk))
                else:
                    asserts.true(env, item in by_check, "%s has %s exception on %s" % (info.block, item, pdk))
    else:
        asserts.equals(env, {}, info.exceptions)
    asserts.equals(env, ctx.attr.guideline_files, _short_paths(info.guideline_files))
    asserts.equals(
        env,
        ctx.attr.electromigration_opt_out or None,
        info.electromigration_opt_out.short_path if info.electromigration_opt_out else None,
        "%s's electromigration_opt_out file" % info.block,
    )
    if ctx.attr.validations:
        has_validation = OutputGroupInfo in target and hasattr(target[OutputGroupInfo], "_validation")
        asserts.true(env, has_validation, "%s has _validation output group" % target.label)
        if has_validation:
            actual = [file.short_path for file in target[OutputGroupInfo]._validation.to_list()]
            for expected in ctx.attr.validations:
                asserts.true(env, expected in actual, "%s's _validation contains %s (got %s)" % (target.label, expected, actual))
    asserts.equals(env, ctx.attr.unsimulated, info.unsimulated)
    asserts.equals(env, ctx.attr.declined_estimates, info.declined_estimates)
    asserts.equals(env, json.decode(ctx.attr.estimate_overrides), info.estimate_overrides)
    asserts.equals(env, json.decode(ctx.attr.simulations), json.decode(json.encode(info.simulations)))
    asserts.equals(env, json.decode(ctx.attr.symmetry_simulations), json.decode(json.encode(info.symmetry_simulations)))
    asserts.equals(env, ctx.attr.diagram or None, info.diagram.file.short_path if info.diagram else None)
    if info.diagram:
        asserts.equals(env, info.diagram.file.short_path, info.layout, "a diagram's block's layout is its diagram")
        asserts.equals(env, tuple(ctx.attr.diagram_pdks or info.processes), info.diagram.pdks, "a diagram is typed by its block's processes")
        asserts.equals(env, ctx.attr.subcell_depth, info.diagram.subcell_depth, "the levels of a diagram's subcells, its block's")
    asserts.equals(env, ctx.attr.layout_script or None, info.layout_script.file.short_path if info.layout_script else None)
    if info.layout_script:
        asserts.equals(env, info.layout_script.file.short_path, info.layout, "a script's block's layout is its script")
        asserts.equals(env, tuple(info.processes), info.layout_script.pdks, "a script is evaluated on its block's processes")
        asserts.true(env, info.layout_script.descriptors.short_path.endswith("_parameters_descriptors.binpb"), "a script's parameters are read by its block's descriptor set")
        asserts.equals(env, "script_layout", info.layout_script.host.basename, "a script's block draws through the host")
        asserts.equals(env, ctx.attr.subcell_depth, info.layout_script.subcell_depth, "the levels of a script's subcells, its block's")
    asserts.equals(env, bool(ctx.attr.layout) and not ctx.attr.diagram and not ctx.attr.layout_script, info.layout_generator != None, "a block has a layout generator if it has a layout of Python's")
    asserts.true(env, info.parameters_merger != None, "every block has its parameters merger")
    asserts.true(env, info.parameters_encoder != None, "every block has its parameters encoder")
    asserts.equals(env, ctx.attr.script or None, info.script.file.short_path if info.script else None)
    if info.script:
        asserts.equals(env, ctx.attr.parameters_type, info.script.parameters_type)
        asserts.true(env, info.script.descriptors.short_path.endswith("_parameters_descriptors.binpb"), "a schematic file's parameters are read by its block's descriptor set")
    asserts.equals(env, not info.script, info.circuit_writer != None, "every block has its circuit writer but one whose schematic is a file")
    asserts.true(env, info.requirements_checker != None, "every block has its requirements checker")

    # A variant's binaries are its block's.
    for field, path in ctx.attr.binaries.items():
        executable = getattr(info, field).executable.short_path
        asserts.equals(env, path, executable, "%s's %s" % (target.label, field))

    # The block's code, forwarded: what depends on `name` imports its
    # sources and those of the blocks that it uses, and gets them in its
    # runfiles, but `name` has no default files, so that `$(locations)`
    # names none of its private sources.
    sources = [file.short_path for file in target[PyInfo].transitive_sources.to_list()]
    runfiles = [file.short_path for file in target[DefaultInfo].default_runfiles.files.to_list()]
    for source in ctx.attr.sources:
        asserts.true(env, source in sources, "%s imports %s" % (target.label, source))
        asserts.true(env, source in runfiles, "%s's runfiles have %s" % (target.label, source))
    asserts.equals(env, [], target[DefaultInfo].files.to_list())

    # Nothing of the provider's reaches the runfiles: the parameter files
    # of a block reach a test only from the rules that write its
    # arguments, or from its parameters library (`name_parameters`).
    exception_files = [
        file
        for by_check in info.exceptions.values()
        for file in by_check.values()
    ] + list(info.guideline_files.values()) + (
        [info.electromigration_opt_out] if info.electromigration_opt_out else []
    )
    for file in info.parameters_files.values() + info.requirements_files.values() + exception_files:
        asserts.false(env, file.short_path in runfiles, "%s's runfiles have %s" % (target.label, file.short_path))
    return analysistest.end(env)

# Tests that `target_under_test`, a block's `name` (or `name_library`),
# returns the LedareBlockInfo that its ledare_block states, and forwards the
# block's code; or a variant's, its block's code.
block_info_test = analysistest.make(
    _block_info_test_impl,
    attrs = {
        # Dict from a field of the binaries (`layout_generator`,
        # `parameters_merger`, `requirements_checker`,
        # `parameters_encoder`, `circuit_writer`) to the short path of its
        # executable, which a variant's are its block's; others aren't
        # checked.
        "binaries": attr.string_dict(),
        "block": attr.string(mandatory = True),
        # Dict from a field to its child's target, for a parent, whose
        # LedareBlockInfo the parent's child holds.
        "children": attr.string_keyed_label_dict(providers = [LedareBlockInfo]),
        # Dict from a field to the cells that its child's layout actions
        # drew, each "<pdk>=<short path>", which a parent with a layout
        # places, from the child's `name_cells`; not checked if empty.
        "children_cells": attr.string_list_dict(),
        # Dict from a field to its child's circuits from its schematic, each
        # "<pdk>=<short path>", which a parent whose schematic is a file
        # reads, from the child's `name_schematic_circuits`; not checked if
        # empty.
        "children_circuits": attr.string_list_dict(),
        # Dict from an estimate of Ledare's that the block declines to why.
        "declined_estimates": attr.string_dict(),
        # The short path of the block's stick diagram, or none; a variant's
        # is its block's, and its `layout` too.
        "diagram": attr.string(),
        # The processes that type the diagram, its block's: of a variant on
        # fewer, all its block's; empty for `processes`.
        "diagram_pdks": attr.string_list(),
        # Expected short path of `info.electromigration_opt_out`, or empty for None.
        "electromigration_opt_out": attr.string(),
        # A dict from process to estimate to its override, as json.encode
        # gives it.
        "estimate_overrides": attr.string(default = "{}"),
        # Dict from process to list of expected check keys or "<check>=<short path>"
        # entries in `info.exceptions`.
        "exceptions": attr.string_list_dict(),
        "generator": attr.string(mandatory = True),
        # Dict from process to expected short path of `info.guideline_files`.
        "guideline_files": attr.string_dict(),
        # The layout generator, "module:function", or none.
        "layout": attr.string(),
        # The short path of the program that edits what the layout drew, a
        # fixture's (`layout_edit`), or none; a variant's is its block's.
        "layout_edit": attr.string(),
        # The short path of the block's procedural layout, or none; a
        # variant's is its block's, and its `layout` too.
        "layout_script": attr.string(),
        "parameters_files": attr.string_dict(mandatory = True),
        # The full name of a schematic file's parameters message, checked
        # where `script` is set.
        "parameters_type": attr.string(),
        "processes": attr.string_list(mandatory = True),
        "requirements_files": attr.string_dict(mandatory = True),
        # The short path of the block's schematic file, a script or a drawn
        # schematic, or none; a variant's is its block's.
        "script": attr.string(),
        # The spec checks' schedule, as json.encode gives a
        # simulation_schedule(...).
        "simulations": attr.string(mandatory = True),
        # Python sources that what depends on the block must import.
        "sources": attr.string_list(mandatory = True),
        "spec": attr.string(mandatory = True),
        # The levels of the stick diagram's subcells, checked where the
        # block has a diagram; a variant's are its block's.
        "subcell_depth": attr.int(default = 1),
        # The symmetry test's schedule, as `simulations`.
        "symmetry_simulations": attr.string(mandatory = True),
        # Dict from a kind of simulation that its spec checks leave out to
        # why.
        "unsimulated": attr.string_dict(),
        # Short paths expected in OutputGroupInfo._validation when set.
        "validations": attr.string_list(),
    },
)
