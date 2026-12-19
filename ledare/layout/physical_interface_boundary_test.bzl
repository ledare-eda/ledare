# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests of the physical interface Bazel action boundary,
provider invariants, inspection decoupling, and edge-case child bindings."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ledare:block_info.bzl", "LedareBlockInfo")
load("//ledare:internal.bzl", "INTERNAL")
load("//ledare/layout:layout.bzl", "LedareCellsInfo", "LedareLayoutInfo", "LedareLayoutViewInfo")

visibility(INTERNAL)

_FORBIDDEN_INPUT_PARTS = (
    "_matching_report",
    "_matching_evidence",
    "_matching_index",
    "_signoff",
    "_simulations",
    "_postlayout_",
    "_lvs",
    "_extraction",
    "_bench_scenes",
    "_child_baselines",
    ".bench",
    ".spec",
)

def _physical_interface_actions_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    layout = target[LedareLayoutInfo]
    view = target[LedareLayoutViewInfo]
    actions = analysistest.target_actions(env)

    # Verify provider fields & canonical label.
    asserts.equals(env, ctx.attr.label, str(layout.label))
    asserts.equals(env, ctx.attr.pdk, layout.pdk)
    asserts.equals(env, ctx.attr.physical_interface, layout.physical_interface.short_path)
    asserts.equals(env, ctx.attr.candidate, layout.interface_candidate.short_path)
    asserts.equals(env, ctx.attr.report, layout.interface_report.short_path)

    # LedareLayoutViewInfo mirrors candidate/report/published handles.
    asserts.equals(env, layout.interface_candidate, view.interface_candidate)
    asserts.equals(env, layout.interface_report, view.interface_report)
    asserts.equals(env, layout.physical_interface, view.physical_interface)

    # OutputGroupInfo exposes unvalidated candidate and report separately from
    # the validated physical_interface.
    out_groups = target[OutputGroupInfo]
    asserts.equals(env, [layout.interface_candidate], out_groups.interface_candidate.to_list())
    asserts.equals(env, [layout.interface_report], out_groups.interface_report.to_list())
    asserts.equals(env, [layout.physical_interface], out_groups.physical_interface.to_list())

    # Separate emit and validate actions.
    emits = [a for a in actions if a.mnemonic == "LedarePhysicalInterfaceEmit"]
    validates = [a for a in actions if a.mnemonic == "LedarePhysicalInterfaceValidate"]
    asserts.equals(env, 1, len(emits), "%s has one LedarePhysicalInterfaceEmit action" % target.label)
    asserts.equals(env, 1, len(validates), "%s has one LedarePhysicalInterfaceValidate action" % target.label)
    if len(emits) == 1 and len(validates) == 1:
        emit = emits[0]
        validate = validates[0]
        asserts.equals(
            env,
            sorted([ctx.attr.candidate, ctx.attr.report]),
            sorted([f.short_path for f in emit.outputs.to_list()]),
            "emit writes candidate and report only",
        )
        asserts.equals(
            env,
            [ctx.attr.physical_interface],
            [f.short_path for f in validate.outputs.to_list()],
            "validate publishes physical_interface only",
        )
        emit_inputs = [f.short_path for f in emit.inputs.to_list()]
        validate_inputs = [f.short_path for f in validate.inputs.to_list()]
        if ctx.attr.bindings:
            asserts.true(env, ctx.attr.bindings in emit_inputs, "emit reads bindings %s" % ctx.attr.bindings)
        asserts.true(env, ctx.attr.candidate in validate_inputs, "validate reads candidate")
        asserts.true(env, ctx.attr.report in validate_inputs, "validate reads report")

        # Verify expected direct child bindings on both emit and validate.
        for child_spec in ctx.attr.expected_children:
            # Format: "<field>|<target_label>|<cells_short_path>|<iface_short_path>"
            parts = child_spec.split("|")
            field, child_label, cells_sp, iface_sp = parts[0], parts[1], parts[2], parts[3]
            asserts.true(env, cells_sp in emit_inputs, "emit reads child cells %s" % cells_sp)
            asserts.true(env, iface_sp in emit_inputs, "emit reads child interface %s" % iface_sp)
            asserts.true(env, cells_sp in validate_inputs, "validate reads child cells %s" % cells_sp)
            asserts.true(env, iface_sp in validate_inputs, "validate reads child interface %s" % iface_sp)
            prefix = "--child=%s|%s|" % (field, child_label)
            emit_matched = [a for a in emit.argv if a.startswith(prefix) and a.endswith("|" + iface_sp) or (a.startswith(prefix) and ("/" + iface_sp) in a)]
            val_matched = [a for a in validate.argv if a.startswith(prefix) and (a.endswith("|" + iface_sp) or ("/" + iface_sp) in a)]
            asserts.equals(env, 1, len(emit_matched), "emit passes child %s" % child_spec)
            asserts.equals(env, 1, len(val_matched), "validate passes child %s" % child_spec)

    # Zero action on block_layout may read matching judgment, bench, simulation,
    # LVS, extraction, or sign-off artifacts.
    for action in actions:
        for inp in action.inputs.to_list():
            sp = inp.short_path
            for forbidden in _FORBIDDEN_INPUT_PARTS:
                asserts.false(
                    env,
                    forbidden in sp,
                    "%s action %s must not read %s (matched %s)" % (target.label, action.mnemonic, sp, forbidden),
                )
    return analysistest.end(env)

physical_interface_actions_test = analysistest.make(
    _physical_interface_actions_test_impl,
    attrs = {
        "bindings": attr.string(),
        "candidate": attr.string(mandatory = True),
        "expected_children": attr.string_list(),
        "label": attr.string(mandatory = True),
        "pdk": attr.string(mandatory = True),
        "physical_interface": attr.string(mandatory = True),
        "report": attr.string(mandatory = True),
    },
)

def _block_physical_interfaces_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = target[LedareBlockInfo]
    asserts.equals(env, ctx.attr.label, str(info.label))

    # Every child must have identical PDK key sets in cells and physical_interfaces.
    for field, child in info.children.items():
        asserts.equals(
            env,
            sorted(child.cells.keys()),
            sorted(child.physical_interfaces.keys()),
            "%s child `%s` cells and physical_interfaces PDK keys match" % (info.label, field),
        )

    if ctx.attr.child_labels:
        asserts.equals(
            env,
            ctx.attr.child_labels,
            {field: str(child.info.label) for field, child in info.children.items()},
            "%s children canonical labels" % info.label,
        )

    if ctx.attr.expect_empty_children_pdks:
        for field, child in info.children.items():
            asserts.equals(env, {}, child.cells, "%s child `%s` cells empty for layoutless parent" % (info.label, field))
            asserts.equals(env, {}, child.physical_interfaces, "%s child `%s` physical_interfaces empty for layoutless parent" % (info.label, field))

    for field, expected_entries in ctx.attr.child_interfaces.items():
        asserts.true(env, field in info.children, "%s has child field `%s`" % (info.label, field))
        if field in info.children:
            actual = sorted([
                "%s=%s" % (pdk, f.short_path)
                for pdk, f in info.children[field].physical_interfaces.items()
            ])
            asserts.equals(env, sorted(expected_entries), actual, "%s child `%s` physical_interfaces" % (info.label, field))
    return analysistest.end(env)

block_physical_interfaces_test = analysistest.make(
    _block_physical_interfaces_test_impl,
    attrs = {
        "child_interfaces": attr.string_list_dict(),
        "child_labels": attr.string_dict(),
        "expect_empty_children_pdks": attr.bool(default = False),
        "label": attr.string(mandatory = True),
    },
)

def _cells_info_interface_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = target[LedareCellsInfo]
    asserts.equals(env, ctx.attr.label, str(info.label))
    asserts.equals(env, ctx.attr.pdk, info.pdk)
    asserts.equals(env, ctx.attr.physical_interface, info.physical_interface.short_path)
    return analysistest.end(env)

cells_info_interface_test = analysistest.make(
    _cells_info_interface_test_impl,
    attrs = {
        "label": attr.string(mandatory = True),
        "pdk": attr.string(mandatory = True),
        "physical_interface": attr.string(mandatory = True),
    },
)

def _layout_view_independent_of_validation_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    for action in analysistest.target_actions(env):
        for inp in action.inputs.to_list():
            asserts.false(
                env,
                inp.basename.endswith("_physical_interface.binpb"),
                "%s action %s must not depend on validated physical_interface (%s)" % (
                    target.label,
                    action.mnemonic,
                    inp.short_path,
                ),
            )
    return analysistest.end(env)

layout_view_independent_of_validation_test = analysistest.make(
    _layout_view_independent_of_validation_test_impl,
)
