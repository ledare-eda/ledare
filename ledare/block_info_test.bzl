# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests of what a block's `name` returns: LedareBlockInfo, and its code."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("@rules_python//python:py_info.bzl", "PyInfo")
load(":block_info.bzl", "LedareBlockInfo", "LedareBlockUnderTestFilesInfo", "LedareChildBaselinesInfo", "LedareMatchingEvidenceInfo")
load(":internal.bzl", "INTERNAL")
load(":listing.bzl", "ESTIMATE_KINDS")

_ESTIMATE_REASON_READERS = ["signoff", "spec", "table"]

visibility(INTERNAL)

def _short_paths(files):
    return {pdk: file.short_path for pdk, file in files.items()}

def _block_info_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = target[LedareBlockInfo]
    asserts.equals(env, ctx.attr.block, info.block)
    asserts.equals(env, ctx.attr.pex or ("full" if ctx.attr.layout else "none"), info.pex)
    asserts.equals(env, ctx.attr.pex_overrides, info.pex_overrides)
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
    asserts.equals(env, ctx.attr.generator, info.generator.short_path, "%s's generator file, a variant's its block's" % info.block)
    asserts.equals(
        env,
        ctx.attr.generator.removesuffix(".binpb") + "_identity.binpb",
        info.generator_identity.short_path,
        "%s's generator's identity, beside its generator file" % info.block,
    )
    asserts.equals(env, ctx.attr.spec, info.spec)
    if ctx.attr.spec_pdks:
        asserts.equals(env, tuple(ctx.attr.spec_pdks), info.spec_pdks, "%s's spec_pdks" % info.block)
    asserts.equals(
        env,
        ctx.attr.process or None,
        info.process.short_path if info.process else None,
        "%s's compiled gradients data" % info.block,
    )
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
    asserts.equals(env, ctx.attr.transient_figures_files, _short_paths(info.transient_figures_files))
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

    # What the target takes of Ledare's estimates: its own extraction's
    # files, of every kind on every process, of every target, with or
    # without an exceptions file; and its files of reasons, of every reader,
    # of a target with one alone.
    package, _, target_name = info.block.removeprefix("//").partition(":")
    extraction = ctx.attr.estimates_extraction or "%s/%s_exceptions_extract" % (package, target_name)
    asserts.equals(env, sorted(info.processes), sorted(info.estimates.keys()), "%s's processes of estimates" % info.block)
    for pdk, by_kind in info.estimates.items():
        asserts.equals(env, sorted(ESTIMATE_KINDS), sorted(by_kind.keys()), "%s's kinds of estimates on %s" % (info.block, pdk))
        for kind, found in by_kind.items():
            asserts.equals(env, "%s/%s/%s_estimates.binpb" % (extraction, pdk, kind), found.short_path)
    if info.exceptions or ctx.attr.reasons:
        asserts.equals(env, sorted(info.processes), sorted(info.estimate_reasons.keys()), "%s's processes of reasons" % info.block)
        for pdk, by_reader in info.estimate_reasons.items():
            asserts.equals(env, _ESTIMATE_REASON_READERS, sorted(by_reader.keys()))
            for reader, found in by_reader.items():
                asserts.equals(env, "%s/%s/estimates_%s.binpb" % (extraction, pdk, reader), found.short_path)
    else:
        asserts.equals(env, {}, info.estimate_reasons)
    asserts.equals(env, sorted(info.processes), sorted(info.effective_inputs.keys()), "%s's processes of effective_inputs" % info.block)
    asserts.equals(env, sorted(info.processes), sorted(info.inheritable_effective_inputs.keys()), "%s's processes of inheritable_effective_inputs" % info.block)
    for pdk in info.processes:
        expected_effective = ctx.attr.effective_inputs.get(
            pdk,
            "%s/%s/%s.binpb" % (
                extraction,
                pdk,
                "inheritable_effective_inputs" if ctx.attr.estimates_extraction else "effective_inputs",
            ),
        )
        expected_inheritable = ctx.attr.inheritable_effective_inputs.get(
            pdk,
            "%s/%s/inheritable_effective_inputs.binpb" % (extraction, pdk),
        )
        asserts.equals(env, expected_effective, info.effective_inputs[pdk].short_path, "%s's effective_inputs on %s" % (info.block, pdk))
        asserts.equals(env, expected_inheritable, info.inheritable_effective_inputs[pdk].short_path, "%s's inheritable_effective_inputs on %s" % (info.block, pdk))
    asserts.equals(env, ctx.attr.simulation_stages, info.simulations.stages, "%s's spec checks' simulation stages" % info.block)
    asserts.equals(env, ctx.attr.symmetry_stages, info.symmetry_simulations.stages, "%s's symmetry test's simulation stages" % info.block)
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
    asserts.equals(env, bool(info.layout), bool(info.diagram or info.layout_script), "a block's layout is its stick diagram or its procedural layout")
    asserts.true(env, info.script != None, "every block has a schematic file")
    asserts.equals(env, ctx.attr.script, info.script.file.short_path)
    asserts.equals(env, ctx.attr.parameters_message, info.script.parameters_message)
    asserts.true(env, info.script.descriptors.short_path.endswith("_parameters_descriptors.binpb"), "a schematic file's parameters are read by its block's descriptor set")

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

    # Nothing of the provider's reaches the runfiles: the generator file
    # and the parameter files of a block reach a test only from the rules
    # that write its arguments, or from its description
    # (`name_description`).
    exception_files = [
        file
        for by_check in info.exceptions.values()
        for file in by_check.values()
    ] + list(info.guideline_files.values()) + list(info.transient_figures_files.values()) + (
        list(info.effective_inputs.values()) + list(info.inheritable_effective_inputs.values())
    ) + (
        [info.electromigration_opt_out] if info.electromigration_opt_out else []
    ) + [
        file
        for by_kind in info.estimates.values()
        for file in by_kind.values()
    ] + [
        file
        for by_reader in info.estimate_reasons.values()
        for file in by_reader.values()
    ]
    for file in [info.generator] + ([info.process] if info.process else []) + info.parameters_files.values() + info.requirements_files.values() + exception_files:
        asserts.false(env, file.short_path in runfiles, "%s's runfiles have %s" % (target.label, file.short_path))
    return analysistest.end(env)

# Tests that `target_under_test`, a block's `name` (or `name_library`),
# returns the LedareBlockInfo that its ledare_block states, and forwards the
# block's code; or a variant's, its block's code.
block_info_test = analysistest.make(
    _block_info_test_impl,
    attrs = {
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
        # The short path of the block's stick diagram, or none; a variant's
        # is its block's, and its `layout` too.
        "diagram": attr.string(),
        # The processes that type the diagram, its block's: of a variant on
        # fewer, all its block's; empty for `processes`.
        "diagram_pdks": attr.string_list(),
        # Optional dict from process to expected short path of `info.effective_inputs`.
        "effective_inputs": attr.string_dict(),
        # Expected short path of `info.electromigration_opt_out`, or empty for None.
        "electromigration_opt_out": attr.string(),
        # The short path of the target's extraction's directory, whose files
        # of estimates it has; empty for `<package>/<name>_exceptions_extract`
        # of the block's label.
        "estimates_extraction": attr.string(),
        # Dict from process to list of expected check keys or "<check>=<short path>"
        # entries in `info.exceptions`.
        "exceptions": attr.string_list_dict(),
        # The short path of the block's generator file, which its `name`
        # writes (`name_library` for a block that isn't finished), and its
        # identity's file beside it; a variant's are its block's.
        "generator": attr.string(mandatory = True),
        # Dict from process to expected short path of `info.guideline_files`.
        "guideline_files": attr.string_dict(),
        # Optional dict from process to expected short path of `info.inheritable_effective_inputs`.
        "inheritable_effective_inputs": attr.string_dict(),
        # The short path of the block's stick diagram or procedural layout,
        # or none.
        "layout": attr.string(),
        # The short path of the program that edits what the layout drew, a
        # fixture's (`layout_edit`), or none; a variant's is its block's.
        "layout_edit": attr.string(),
        # The short path of the block's procedural layout, or none; a
        # variant's is its block's, and its `layout` too.
        "layout_script": attr.string(),
        "parameters_files": attr.string_dict(mandatory = True),
        # The full name of the schematic file's parameters message.
        "parameters_message": attr.string(mandatory = True),
        # How much of its extracted wiring its simulations have, and of the
        # blocks below it, by the text of their Labels.
        "pex": attr.string(),
        "pex_overrides": attr.string_dict(),
        # Expected short path of `info.process`, or empty for None.
        "process": attr.string(),
        "processes": attr.string_list(mandatory = True),
        # Whether it has files of reasons, beside a target with an
        # exceptions file: a variant that inherits its block's
        # (`inherit_estimates`), whose block has one.
        "reasons": attr.bool(),
        "requirements_files": attr.string_dict(mandatory = True),
        # The short path of the block's schematic file, a script or a drawn
        # schematic; a variant's is its block's.
        "script": attr.string(mandatory = True),
        # The spec checks' simulation stages, `simulation_stages`, a
        # variant's its block's where it states none.
        "simulation_stages": attr.int(mandatory = True),
        # Python sources that what depends on the block must import.
        "sources": attr.string_list(mandatory = True),
        "spec": attr.string(mandatory = True),
        # Expected `info.spec_pdks` when non-empty.
        "spec_pdks": attr.string_list(),
        # The levels of the stick diagram's subcells, checked where the
        # block has a diagram; a variant's are its block's.
        "subcell_depth": attr.int(default = 1),
        # The symmetry test's simulation stages, Ledare's own.
        "symmetry_stages": attr.int(mandatory = True),
        # Dict from process to expected short path of `info.transient_figures_files`.
        "transient_figures_files": attr.string_dict(),
        # Dict from a kind of simulation that its spec checks leave out to
        # why.
        "unsimulated": attr.string_dict(),
        # Short paths expected in OutputGroupInfo._validation when set.
        "validations": attr.string_list(),
    },
)

def _block_under_test_files_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = target[LedareBlockUnderTestFilesInfo]
    asserts.equals(env, ctx.attr.block, info.block)
    if ctx.attr.label:
        asserts.equals(env, ctx.attr.label, str(info.label))
    asserts.equals(env, ctx.attr.processes, info.processes)
    asserts.equals(env, ctx.attr.has_spec, info.has_spec)
    asserts.equals(env, ctx.attr.has_layout, info.has_layout)
    asserts.equals(env, ctx.attr.schematic, _short_paths(info.schematic))
    asserts.equals(env, ctx.attr.extracted, _short_paths(info.extracted))
    asserts.equals(
        env,
        ctx.attr.children,
        {field: child.block for field, child in info.children.items()},
    )
    for field, child_target in ctx.attr.child_targets.items():
        asserts.true(env, field in info.children, "%s has child `%s`" % (info.block, field))
        if field in info.children:
            asserts.equals(
                env,
                child_target[LedareBlockUnderTestFilesInfo],
                info.children[field],
                "%s's child `%s` carries its target's LedareBlockUnderTestFilesInfo" % (info.block, field),
            )
    expected_schematic = [info.schematic[pdk].short_path for pdk in info.processes if pdk in info.schematic]
    expected_extracted = [info.extracted[pdk].short_path for pdk in info.processes if pdk in info.extracted]
    asserts.equals(
        env,
        expected_schematic + expected_extracted,
        [file.short_path for file in target[DefaultInfo].files.to_list()],
        "%s's default files are its own block_under_test files alone" % target.label,
    )
    groups = target[OutputGroupInfo]
    asserts.equals(
        env,
        expected_schematic,
        [file.short_path for file in groups.schematic.to_list()],
        "%s's schematic output group" % target.label,
    )
    asserts.equals(
        env,
        expected_extracted,
        [file.short_path for file in groups.extracted.to_list()],
        "%s's extracted output group" % target.label,
    )
    if ctx.attr.validations:
        has_validation = hasattr(groups, "_validation")
        asserts.true(env, has_validation, "%s has _validation output group" % target.label)
        if has_validation:
            actual = [file.short_path for file in groups._validation.to_list()]
            for expected in ctx.attr.validations:
                asserts.true(env, expected in actual, "%s's _validation contains %s (got %s)" % (target.label, expected, actual))
    return analysistest.end(env)

# Tests that `target_under_test`, a block's or variant's
# `name_block_under_test_files`, returns the expected
# `LedareBlockUnderTestFilesInfo` and exposes only its own `block_under_test`
# files in `DefaultInfo` and its `schematic`/`extracted` output groups.
block_under_test_files_test = analysistest.make(
    _block_under_test_files_test_impl,
    attrs = {
        "block": attr.string(mandatory = True),
        # Optional dict from child field to child's `<child>_block_under_test_files`
        # target, verifying provider equality.
        "child_targets": attr.string_keyed_label_dict(providers = [LedareBlockUnderTestFilesInfo]),
        # Expected dict from effective child field to child's `block` label.
        "children": attr.string_dict(),
        # Expected dict from process to extracted `block_under_test.binpb` short path.
        "extracted": attr.string_dict(),
        "has_layout": attr.bool(mandatory = True),
        "has_spec": attr.bool(mandatory = True),
        # Optional expected stringified repository-qualified `info.label`.
        "label": attr.string(),
        "processes": attr.string_list(mandatory = True),
        # Expected dict from process to schematic `block_under_test.binpb` short path.
        "schematic": attr.string_dict(),
        # Short paths expected in OutputGroupInfo._validation when set.
        "validations": attr.string_list(),
    },
)

def _fake_block_under_test_files_impl(ctx):
    return [
        LedareBlockUnderTestFilesInfo(
            block = ctx.attr.block,
            children = {},
            declarations = {},
            extracted = {},
            has_layout = False,
            has_spec = False,
            label = Label(ctx.attr.label),
            processes = ctx.attr.processes,
            schematic = {},
        ),
    ]

# Test-only provider stub returning a `LedareBlockUnderTestFilesInfo` with an
# explicit `block` report string and repository-qualified `label`, for testing
# cross-repository alias refusals where two repositories share `//package:name`.
fake_block_under_test_files = rule(
    implementation = _fake_block_under_test_files_impl,
    attrs = {
        "block": attr.string(mandatory = True),
        "label": attr.string(mandatory = True),
        "processes": attr.string_list(default = ["gf180mcuD"]),
    },
)

def _child_baselines_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = target[LedareChildBaselinesInfo]
    asserts.equals(env, ctx.attr.block, info.block)
    if ctx.attr.label:
        asserts.equals(env, ctx.attr.label, str(info.label))
    asserts.equals(env, ctx.attr.pdk, info.pdk)
    asserts.equals(env, ctx.attr.has_layout, info.has_layout)
    asserts.equals(env, ctx.attr.has_layout, info.reports != None)
    if ctx.attr.effective_inputs:
        asserts.equals(env, ctx.attr.effective_inputs, info.effective_inputs.short_path)
    if ctx.attr.arguments:
        asserts.equals(env, ctx.attr.arguments, info.arguments.file.short_path)
    asserts.equals(
        env,
        ctx.attr.children,
        {field: child.block for field, child in info.children.items()},
    )
    for field, child_target in ctx.attr.child_targets.items():
        asserts.true(env, field in info.children, "%s has child `%s`" % (info.block, field))
        if field in info.children:
            asserts.equals(
                env,
                child_target[LedareChildBaselinesInfo],
                info.children[field],
                "%s's child `%s` carries its target's LedareChildBaselinesInfo" % (info.block, field),
            )
    asserts.equals(
        env,
        [info.effective_inputs.short_path],
        [file.short_path for file in target[DefaultInfo].files.to_list()],
        "%s's default files are its own effective_inputs alone" % target.label,
    )
    if ctx.attr.validations:
        groups = target[OutputGroupInfo]
        has_validation = hasattr(groups, "_validation")
        asserts.true(env, has_validation, "%s has _validation output group" % target.label)
        if has_validation:
            actual = [file.short_path for file in groups._validation.to_list()]
            for expected in ctx.attr.validations:
                asserts.true(env, expected in actual, "%s's _validation contains %s (got %s)" % (target.label, expected, actual))
    return analysistest.end(env)

# Tests that `target_under_test`, a block's or variant's
# `name_<pdk>_child_baselines`, returns the expected `LedareChildBaselinesInfo`
# and exposes only its own `effective_inputs` file in `DefaultInfo`.
child_baselines_test = analysistest.make(
    _child_baselines_test_impl,
    attrs = {
        "arguments": attr.string(),
        "block": attr.string(mandatory = True),
        # Optional dict from child field to child's `<child>_<pdk>_child_baselines`
        # target, verifying provider equality.
        "child_targets": attr.string_keyed_label_dict(providers = [LedareChildBaselinesInfo]),
        # Expected dict from effective child field to child's `block` label.
        "children": attr.string_dict(),
        "effective_inputs": attr.string(),
        "has_layout": attr.bool(mandatory = True),
        # Optional expected stringified repository-qualified `info.label`.
        "label": attr.string(),
        "pdk": attr.string(mandatory = True),
        # Short paths expected in OutputGroupInfo._validation when set.
        "validations": attr.string_list(),
    },
)

def _fake_child_baselines_impl(ctx):
    dummy = ctx.actions.declare_file(ctx.label.name + "_dummy.binpb")
    ctx.actions.write(dummy, "")
    return [
        LedareChildBaselinesInfo(
            arguments = struct(file = dummy, runfiles = ctx.runfiles(files = [dummy])),
            block = ctx.attr.block,
            children = {},
            effective_inputs = dummy,
            has_layout = False,
            label = Label(ctx.attr.label),
            pdk = ctx.attr.pdk,
            reports = None,
        ),
    ]

# Test-only provider stub returning a `LedareChildBaselinesInfo` with explicit
# `block`, canonical `label`, and `pdk`, for testing cross-repository alias and
# PDK mismatch refusals.
fake_child_baselines = rule(
    implementation = _fake_child_baselines_impl,
    attrs = {
        "block": attr.string(mandatory = True),
        "label": attr.string(mandatory = True),
        "pdk": attr.string(default = "gf180mcuD"),
    },
)

def _matching_evidence_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = target[LedareMatchingEvidenceInfo]
    asserts.equals(env, ctx.attr.label, str(info.label))
    asserts.equals(env, ctx.attr.pdk, info.pdk)
    asserts.equals(env, ctx.attr.index, info.index.short_path)

    # The evidence that the target's own matching report writes, of a
    # target with a layout; none of one without.
    short_path = lambda file: file.short_path if file else ""
    asserts.equals(
        env,
        ctx.attr.evidence,
        short_path(info.evidence),
        "%s's evidence is its own report's, or none without a layout" % target.label,
    )
    asserts.equals(
        env,
        sorted(ctx.attr.indices),
        sorted([file.short_path for file in info.indices.to_list()]),
        "%s's indices are its own and every target's below it" % target.label,
    )
    asserts.equals(
        env,
        ctx.attr.children,
        {field: str(child.label) for field, child in info.children.items()},
    )
    for field, child_target in ctx.attr.child_targets.items():
        asserts.true(env, field in info.children, "%s has child `%s`" % (target.label, field))
        if field in info.children:
            asserts.equals(
                env,
                child_target[LedareMatchingEvidenceInfo],
                info.children[field],
                "%s's child `%s` carries its target's LedareMatchingEvidenceInfo" % (target.label, field),
            )
    for field, evidence in ctx.attr.child_evidence.items():
        asserts.true(env, field in info.children, "%s has child `%s`" % (target.label, field))
        if field in info.children:
            asserts.equals(
                env,
                evidence,
                short_path(info.children[field].evidence),
                "%s's child `%s` carries its own evidence" % (target.label, field),
            )
    asserts.equals(
        env,
        [ctx.attr.index] + ([ctx.attr.evidence] if ctx.attr.evidence else []),
        [file.short_path for file in target[DefaultInfo].files.to_list()],
        "%s's default files are its own index and evidence" % target.label,
    )
    return analysistest.end(env)

# Tests that `target_under_test`, a block's or variant's
# `name_<pdk>_matching_evidence`, returns the expected
# `LedareMatchingEvidenceInfo`: its label, process and own index, the indices
# of every target below it, its effective children, and its evidence, the
# one that its own matching report writes, or none without a layout; and
# exposes its own index and evidence in `DefaultInfo`.
matching_evidence_test = analysistest.make(
    _matching_evidence_test_impl,
    attrs = {
        # Optional dict from child field to the expected short path of
        # that child's evidence, "" for none.
        "child_evidence": attr.string_dict(),
        # Optional dict from child field to child's
        # `<child>_<pdk>_matching_evidence` target, verifying provider
        # equality.
        "child_targets": attr.string_keyed_label_dict(providers = [LedareMatchingEvidenceInfo]),
        # Expected dict from effective child field to the child's stringified
        # repository-qualified label.
        "children": attr.string_dict(),
        # Expected short path of the target's evidence, "" for none.
        "evidence": attr.string(),
        # Expected short path of the target's own index.
        "index": attr.string(mandatory = True),
        # Expected short paths of its own index and every index below it.
        "indices": attr.string_list(mandatory = True),
        # Expected stringified repository-qualified `info.label`.
        "label": attr.string(mandatory = True),
        "pdk": attr.string(mandatory = True),
    },
)

def _fake_matching_evidence_impl(ctx):
    index = ctx.actions.declare_file(ctx.label.name + "_index.binpb")
    ctx.actions.write(index, "")
    return [
        LedareMatchingEvidenceInfo(
            children = {},
            evidence = None,
            index = index,
            indices = depset([index]),
            label = Label(ctx.attr.label),
            pdk = ctx.attr.pdk,
        ),
    ]

# Test-only provider stub returning a `LedareMatchingEvidenceInfo` with an
# explicit canonical `label` and `pdk`, for testing cross-repository alias and
# PDK mismatch refusals.
fake_matching_evidence = rule(
    implementation = _fake_matching_evidence_impl,
    attrs = {
        "label": attr.string(mandatory = True),
        "pdk": attr.string(default = "gf180mcuD"),
    },
)
