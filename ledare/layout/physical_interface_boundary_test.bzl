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

def _is_subcell_level_action(action):
    if action.mnemonic.startswith("LedareSubcellsLevel"):
        return True
    if action.mnemonic == "StarlarkMapActionTemplate":
        return any([
            "_level_" in f.basename and f.basename.endswith("_bindings")
            for f in action.outputs.to_list()
        ])
    return False

def _physical_interface_actions_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    layout = target[LedareLayoutInfo]
    view = target[LedareLayoutViewInfo]
    actions = analysistest.target_actions(env)

    # Verify provider fields & canonical label.
    asserts.equals(env, ctx.attr.label, str(layout.label))
    asserts.equals(env, ctx.attr.pdk, layout.pdk)
    asserts.equals(env, ctx.attr.candidate, layout.interface_candidate.short_path)
    asserts.equals(env, ctx.attr.report, layout.interface_report.short_path)
    if ctx.attr.edited:
        asserts.equals(env, None, layout.drawing_bindings, "edited fixture layout omits invalidated drawing_bindings")
    else:
        asserts.true(env, layout.drawing_bindings != None, "layout exposes drawing_bindings")

    checked = bool(ctx.attr.physical_interface)
    if checked:
        asserts.true(env, layout.physical_interface != None, "checked layout publishes physical_interface")
        asserts.true(env, layout.interface_identity != None, "checked layout publishes interface_identity")
        if layout.physical_interface != None:
            asserts.equals(env, ctx.attr.physical_interface, layout.physical_interface.short_path)
        if layout.interface_identity != None:
            asserts.equals(env, ctx.attr.interface_identity, layout.interface_identity.short_path)
    else:
        asserts.equals(env, None, layout.physical_interface, "legacy layout publishes no physical_interface")
        asserts.equals(env, None, layout.interface_identity, "legacy layout publishes no interface_identity")

    # LedareLayoutViewInfo mirrors candidate/report/published handles.
    asserts.equals(env, layout.interface_candidate, view.interface_candidate)
    asserts.equals(env, layout.interface_report, view.interface_report)
    asserts.equals(env, layout.physical_interface, view.physical_interface)
    asserts.equals(env, layout.interface_identity, view.interface_identity)

    # OutputGroupInfo exposes unvalidated candidate, report, and drawing_bindings
    # separately from validated physical_interface and interface_identity.
    out_groups = target[OutputGroupInfo]
    if ctx.attr.edited:
        asserts.equals(env, [], out_groups.drawing_bindings.to_list())
    else:
        asserts.equals(env, [layout.drawing_bindings], out_groups.drawing_bindings.to_list())
    asserts.equals(env, [layout.interface_candidate], out_groups.interface_candidate.to_list())
    asserts.equals(env, [layout.interface_report], out_groups.interface_report.to_list())
    if checked:
        asserts.equals(env, [layout.physical_interface], out_groups.physical_interface.to_list())
        asserts.equals(env, [layout.interface_identity], out_groups.interface_identity.to_list())
    else:
        asserts.equals(env, [], out_groups.physical_interface.to_list())
        asserts.equals(env, [], out_groups.interface_identity.to_list())

    # Separate emit and (for checked layouts only) validate actions.
    emits = [a for a in actions if a.mnemonic == "LedarePhysicalInterfaceEmit"]
    validates = [a for a in actions if a.mnemonic == "LedarePhysicalInterfaceValidate"]
    asserts.equals(env, 1, len(emits), "%s has one LedarePhysicalInterfaceEmit action" % target.label)
    expected_validates = 1 if checked else 0
    asserts.equals(env, expected_validates, len(validates), "%s has %d LedarePhysicalInterfaceValidate action(s)" % (target.label, expected_validates))
    if len(emits) == 1:
        emit = emits[0]
        expected_emit_outputs = [ctx.attr.candidate, ctx.attr.report]
        if checked and layout.drawing_bindings != None:
            expected_emit_outputs.append(layout.drawing_bindings.short_path)
        asserts.equals(
            env,
            sorted(expected_emit_outputs),
            sorted([f.short_path for f in emit.outputs.to_list()]),
            "emit writes candidate, report, and (for checked non-edited layouts) bound drawing_bindings",
        )
        emit_inputs = [f.short_path for f in emit.inputs.to_list()]
        if layout.drawing_bindings != None:
            if checked:
                expected_raw_db = layout.drawing_bindings.short_path.removesuffix("_drawing_bindings.binpb") + "_raw_drawing_bindings.binpb"
                asserts.true(
                    env,
                    expected_raw_db in emit_inputs,
                    "checked emit reads raw drawing_bindings %s" % expected_raw_db,
                )
                asserts.true(
                    env,
                    any([a.startswith("--bound-drawing-bindings=") for a in emit.argv]),
                    "checked emit passes --bound-drawing-bindings",
                )
            else:
                asserts.true(
                    env,
                    layout.drawing_bindings.short_path in emit_inputs,
                    "emit reads drawing_bindings %s" % layout.drawing_bindings.short_path,
                )
                asserts.false(
                    env,
                    any([a.startswith("--bound-drawing-bindings=") for a in emit.argv]),
                    "legacy emit must not pass --bound-drawing-bindings",
                )
            asserts.true(
                env,
                any([a.startswith("--drawing-bindings=") for a in emit.argv]),
                "emit passes --drawing-bindings",
            )
        else:
            asserts.false(
                env,
                any([a.startswith("--drawing-bindings=") for a in emit.argv]),
                "edited fixture emit must not pass invalidated --drawing-bindings",
            )
            asserts.false(
                env,
                any([a.startswith("--bound-drawing-bindings=") for a in emit.argv]),
                "edited fixture emit must not pass --bound-drawing-bindings",
            )
        if ctx.attr.bindings:
            asserts.true(env, ctx.attr.bindings in emit_inputs, "emit reads bindings %s" % ctx.attr.bindings)
        if checked:
            asserts.true(env, "--checked" in emit.argv, "checked emit passes --checked")
            asserts.true(
                env,
                any([a.startswith("--authored-interface=") for a in emit.argv]),
                "checked emit passes --authored-interface",
            )
        else:
            asserts.false(env, "--checked" in emit.argv, "legacy emit does not pass --checked")

        if checked and len(validates) == 1:
            validate = validates[0]
            asserts.equals(
                env,
                sorted([ctx.attr.physical_interface, ctx.attr.interface_identity]),
                sorted([f.short_path for f in validate.outputs.to_list()]),
                "validate publishes physical_interface and interface_identity",
            )
            validate_inputs = [f.short_path for f in validate.inputs.to_list()]
            if layout.drawing_bindings != None:
                asserts.false(
                    env,
                    layout.drawing_bindings.short_path in validate_inputs,
                    "validate must not read private drawing_bindings",
                )
                asserts.false(
                    env,
                    any([a.startswith("--drawing-bindings=") for a in validate.argv]),
                    "validate must not take --drawing-bindings",
                )
            asserts.true(env, ctx.attr.candidate in validate_inputs, "validate reads candidate")
            asserts.true(env, ctx.attr.report in validate_inputs, "validate reads report")
            asserts.true(
                env,
                any([a.startswith("--pdk-descriptor=") for a in validate.argv]),
                "validate passes --pdk-descriptor",
            )
            asserts.true(
                env,
                any([a.startswith("--output-identity=") for a in validate.argv]),
                "validate passes --output-identity",
            )
            if ctx.attr.bindings:
                asserts.true(env, ctx.attr.bindings in validate_inputs, "validate reads bindings %s" % ctx.attr.bindings)

            # Verify expected direct checked child bindings (5-part) on both emit and validate.
            for child_spec in ctx.attr.expected_children:
                # Format: "<field>|<cells_sp>|<iface_sp>|<ident_sp>|<target_label>"
                parts = child_spec.split("|", 4)
                field, cells_sp, iface_sp, ident_sp, child_label = parts[0], parts[1], parts[2], parts[3], parts[4]
                asserts.true(env, cells_sp in emit_inputs, "emit reads child cells %s" % cells_sp)
                asserts.true(env, iface_sp in emit_inputs, "emit reads child interface %s" % iface_sp)
                asserts.true(env, ident_sp in emit_inputs, "emit reads child identity %s" % ident_sp)
                asserts.true(env, cells_sp in validate_inputs, "validate reads child cells %s" % cells_sp)
                asserts.true(env, iface_sp in validate_inputs, "validate reads child interface %s" % iface_sp)
                asserts.true(env, ident_sp in validate_inputs, "validate reads child identity %s" % ident_sp)
                prefix = "--child=%s|" % field
                suffix = "|%s" % child_label
                emit_matched = [
                    a
                    for a in emit.argv
                    if a.startswith(prefix) and a.endswith(suffix) and (("/" + ident_sp + suffix) in a or ("|" + ident_sp + suffix) in a)
                ]
                val_matched = [
                    a
                    for a in validate.argv
                    if a.startswith(prefix) and a.endswith(suffix) and (("/" + ident_sp + suffix) in a or ("|" + ident_sp + suffix) in a)
                ]
                asserts.equals(env, 1, len(emit_matched), "emit passes 5-part child %s" % child_spec)
                asserts.equals(env, 1, len(val_matched), "validate passes 5-part child %s" % child_spec)

    # Zero action on block_layout may read matching judgment, bench, simulation,
    # LVS, extraction, or sign-off artifacts. Neither `LedareSubcellsLevel*` nor
    # `LedareLayout` may read any subcell `bindings` directory or accept
    # `--subcell-bindings` / `--callee-bindings`.
    for action in actions:
        if action.mnemonic == "LedareLayout" or _is_subcell_level_action(action):
            for inp in action.inputs.to_list():
                asserts.false(
                    env,
                    inp.basename.endswith("_bindings") or "_bindings/" in inp.short_path,
                    "%s action %s must not depend on subcell bindings (%s)" % (
                        target.label,
                        action.mnemonic,
                        inp.short_path,
                    ),
                )
            for arg in action.argv or []:
                asserts.false(
                    env,
                    arg.startswith("--subcell-bindings=") or arg.startswith("--callee-bindings="),
                    "%s action %s must not pass %s" % (target.label, action.mnemonic, arg),
                )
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
        "edited": attr.bool(default = False),
        "expected_children": attr.string_list(),
        "interface_identity": attr.string(),
        "label": attr.string(mandatory = True),
        "pdk": attr.string(mandatory = True),
        "physical_interface": attr.string(),
        "report": attr.string(mandatory = True),
    },
)

def _block_physical_interfaces_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    info = target[LedareBlockInfo]
    asserts.equals(env, ctx.attr.label, str(info.label))

    # Every child must have identical PDK key sets in cells, physical_interfaces,
    # and interface_identities.
    for field, child in info.children.items():
        asserts.equals(
            env,
            sorted(child.cells.keys()),
            sorted(child.physical_interfaces.keys()),
            "%s child `%s` cells and physical_interfaces PDK keys match" % (info.label, field),
        )
        asserts.equals(
            env,
            sorted(child.cells.keys()),
            sorted(child.interface_identities.keys()),
            "%s child `%s` cells and interface_identities PDK keys match" % (info.label, field),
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
            asserts.equals(env, {}, child.interface_identities, "%s child `%s` interface_identities empty for layoutless parent" % (info.label, field))

    for field, expected_entries in ctx.attr.child_interfaces.items():
        asserts.true(env, field in info.children, "%s has child field `%s`" % (info.label, field))
        if field in info.children:
            actual = sorted([
                "%s=%s" % (pdk, f.short_path if f != None else "NONE")
                for pdk, f in info.children[field].physical_interfaces.items()
            ])
            asserts.equals(env, sorted(expected_entries), actual, "%s child `%s` physical_interfaces" % (info.label, field))
    for field, expected_entries in ctx.attr.child_identities.items():
        asserts.true(env, field in info.children, "%s has child field `%s`" % (info.label, field))
        if field in info.children:
            actual = sorted([
                "%s=%s" % (pdk, f.short_path if f != None else "NONE")
                for pdk, f in info.children[field].interface_identities.items()
            ])
            asserts.equals(env, sorted(expected_entries), actual, "%s child `%s` interface_identities" % (info.label, field))
    return analysistest.end(env)

block_physical_interfaces_test = analysistest.make(
    _block_physical_interfaces_test_impl,
    attrs = {
        "child_identities": attr.string_list_dict(),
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
    if ctx.attr.physical_interface:
        asserts.true(env, info.physical_interface != None, "checked cells info has physical_interface")
        asserts.true(env, info.interface_identity != None, "checked cells info has interface_identity")
        if info.physical_interface != None:
            asserts.equals(env, ctx.attr.physical_interface, info.physical_interface.short_path)
        if info.interface_identity != None:
            asserts.equals(env, ctx.attr.interface_identity, info.interface_identity.short_path)
    else:
        asserts.equals(env, None, info.physical_interface, "legacy cells info has no physical_interface")
        asserts.equals(env, None, info.interface_identity, "legacy cells info has no interface_identity")
    return analysistest.end(env)

cells_info_interface_test = analysistest.make(
    _cells_info_interface_test_impl,
    attrs = {
        "interface_identity": attr.string(),
        "label": attr.string(mandatory = True),
        "pdk": attr.string(mandatory = True),
        "physical_interface": attr.string(),
    },
)

def _layout_view_independent_of_validation_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    own_stem = target.label.name.removesuffix("_view")
    own_published = own_stem + "_physical_interface.binpb"
    own_identity = own_stem + "_interface_identity.binpb"
    for action in analysistest.target_actions(env):
        child_iface_paths = {}
        for arg in action.argv or []:
            asserts.false(
                env,
                arg.startswith("--physical-interface=") and arg.endswith("_physical_interface.binpb"),
                "%s action %s must pass candidate interface, not validated physical_interface (%s)" % (
                    target.label,
                    action.mnemonic,
                    arg,
                ),
            )
            if arg.startswith("--child-interface="):
                _, _, child_path = arg.removeprefix("--child-interface=").partition("|")
                if child_path:
                    child_iface_paths[child_path] = True
        for inp in action.inputs.to_list():
            asserts.false(
                env,
                inp.basename in (own_published, own_identity),
                "%s action %s must not depend on its own validated physical_interface (%s)" % (
                    target.label,
                    action.mnemonic,
                    inp.short_path,
                ),
            )
            if inp.basename.endswith("_physical_interface.binpb"):
                asserts.true(
                    env,
                    inp.path in child_iface_paths,
                    "%s action %s unexpected validated physical_interface input %s (only direct --child-interface inputs allowed)" % (
                        target.label,
                        action.mnemonic,
                        inp.short_path,
                    ),
                )
    return analysistest.end(env)

layout_view_independent_of_validation_test = analysistest.make(
    _layout_view_independent_of_validation_test_impl,
)

def _subcell_bindings_caching_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    layout = target[LedareLayoutInfo]
    actions = analysistest.target_actions(env)

    layout_actions = [a for a in actions if a.mnemonic == "LedareLayout"]
    merge_actions = [a for a in actions if a.mnemonic == "LedareMergeDrawingBindings"]

    asserts.equals(env, 1, len(layout_actions), "%s has one LedareLayout action" % target.label)
    asserts.equals(env, 1, len(merge_actions), "%s has one LedareMergeDrawingBindings action" % target.label)

    # Zero actions other than `LedareMergeDrawingBindings` (including
    # `LedareLayout`, rows/expansion/script steps, and any exposed
    # `LedareSubcellsLevel*` actions; `ctx.actions.map_directory` templates are
    # verified end-to-end via recorded `drawing_lines`) may read any subcell
    # `bindings` directory or pass `--subcell-bindings` / `--callee-bindings`.
    for action in actions:
        if action.mnemonic == "LedareMergeDrawingBindings":
            continue
        for inp in action.inputs.to_list():
            asserts.false(
                env,
                inp.basename.endswith("_bindings") or "_bindings/" in inp.short_path,
                "%s action %s must not take subcell bindings input %s" % (
                    target.label,
                    action.mnemonic,
                    inp.short_path,
                ),
            )
        for arg in action.argv or []:
            asserts.false(
                env,
                arg.startswith("--subcell-bindings=") or arg.startswith("--callee-bindings="),
                "%s action %s must not pass %s" % (target.label, action.mnemonic, arg),
            )

    local_bindings_sp = None
    if len(layout_actions) == 1:
        draw_action = layout_actions[0]
        draw_inputs = [f.short_path for f in draw_action.inputs.to_list()]
        asserts.true(
            env,
            any([sp.endswith("_level_1_cells") for sp in draw_inputs]),
            "LedareLayout reads level_1_cells",
        )
        local_outs = [
            f.short_path
            for f in draw_action.outputs.to_list()
            if f.basename.endswith("_local_drawing_bindings.binpb")
        ]
        asserts.equals(
            env,
            1,
            len(local_outs),
            "LedareLayout writes local_drawing_bindings.binpb separately from merged drawing_bindings",
        )
        if len(local_outs) == 1:
            local_bindings_sp = local_outs[0]
            asserts.false(
                env,
                local_bindings_sp == layout.drawing_bindings.short_path,
                "LedareLayout must not write merged layout.drawing_bindings directly",
            )

    # `LedareMergeDrawingBindings` merges all levels' `bindings` directories
    # (in level order `level_1`..`level_N`) into raw merged bindings (which for
    # unchecked layouts is `layout.drawing_bindings` directly, and for checked
    # layouts is fed into `LedarePhysicalInterfaceEmit` to bind authored sites).
    if len(merge_actions) == 1:
        merge = merge_actions[0]
        expected_merge_out = (
            layout.drawing_bindings.short_path.removesuffix("_drawing_bindings.binpb") + "_raw_drawing_bindings.binpb" if layout.physical_interface != None else layout.drawing_bindings.short_path
        )
        asserts.equals(
            env,
            [expected_merge_out],
            [f.short_path for f in merge.outputs.to_list()],
            "LedareMergeDrawingBindings writes expected merged drawing_bindings",
        )
        merge_inputs = [f.short_path for f in merge.inputs.to_list()]
        asserts.true(
            env,
            layout.cells.short_path in merge_inputs,
            "LedareMergeDrawingBindings reads layout.cells",
        )
        if local_bindings_sp != None:
            asserts.true(
                env,
                local_bindings_sp in merge_inputs,
                "LedareMergeDrawingBindings reads local_drawing_bindings",
            )
        dir_flags = [a for a in merge.argv if a.startswith("--subcell-bindings-dir=")]
        asserts.equals(
            env,
            ctx.attr.expected_levels,
            len(dir_flags),
            "LedareMergeDrawingBindings passes --subcell-bindings-dir for every level",
        )
        for level in range(1, ctx.attr.expected_levels + 1):
            suffix = "_level_%d_bindings" % level
            asserts.true(
                env,
                any([sp.endswith(suffix) for sp in merge_inputs]),
                "LedareMergeDrawingBindings takes %s as input" % suffix,
            )
            if level <= len(dir_flags):
                asserts.true(
                    env,
                    dir_flags[level - 1].endswith(suffix),
                    "LedareMergeDrawingBindings passes %s at position %d (got %s)" % (
                        suffix,
                        level,
                        dir_flags[level - 1],
                    ),
                )

    return analysistest.end(env)

subcell_bindings_caching_test = analysistest.make(
    _subcell_bindings_caching_test_impl,
    attrs = {
        "expected_levels": attr.int(mandatory = True),
    },
)
