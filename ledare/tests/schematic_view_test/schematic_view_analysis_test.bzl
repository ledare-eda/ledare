# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests of `name_<pdk>_schematic_view`: the actions that write a
drawn schematic's view, of a leaf block, of one that shares its file, of a
hierarchical parent and its variant, and that a parent's circuit/front-end
actions gain no child scene inputs."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")

def _view_actions_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    actions = [a for a in analysistest.target_actions(env) if a.mnemonic == "LedareSchematicView"]
    asserts.equals(env, 2, len(actions), "a page's action and a fragment's")
    stem = target.label.name
    page = [f.basename for f in target[DefaultInfo].files.to_list()]
    asserts.equals(env, [stem + ".html"], page, "the page is the target's file")
    fragment = [f.basename for f in target[OutputGroupInfo].fragment.to_list()]
    asserts.equals(env, [stem + "_fragment.html"], fragment, "the fragment is its output group")
    fragments = 0
    for action in actions:
        argv = action.argv
        inputs = sorted([f.basename for f in action.inputs.to_list() if not f.is_directory])
        for name in ctx.attr.inputs:
            asserts.true(env, name in inputs, "%s reads %s: %s" % (action, name, inputs))
        for name in ctx.attr.absent_inputs:
            asserts.false(env, name in inputs, "%s must not read %s: %s" % (action, name, inputs))
        for argument in ctx.attr.arguments:
            asserts.true(env, argument in argv, "%s is run with %s: %s" % (action, argument, argv))
        if ctx.attr.forbid_hierarchy:
            for arg in argv:
                asserts.false(
                    env,
                    arg.startswith("--child=") or arg.startswith("--module"),
                    "leaf view action must take no hierarchy flags: %s" % arg,
                )
        outputs = [f.basename for f in action.outputs.to_list()]
        if "--fragment" in argv:
            fragments += 1
            asserts.equals(env, [stem + "_fragment.html"], outputs)
        else:
            asserts.equals(env, [stem + ".html"], outputs)

        # No circuit binary is an input: a view waits for no finish, and an
        # intent's reason reruns the view alone.
        for name in inputs:
            asserts.false(
                env,
                name.endswith("_schematic_circuit.binpb"),
                "%s must not read circuit %s" % (action, name),
            )
    asserts.equals(env, 1, fragments, "one action writes the fragment")
    return analysistest.end(env)

# Tests that `target_under_test`, a `name_<pdk>_schematic_view`, runs the
# view's program twice, for its page and its fragment, each with
# `arguments` and reading `inputs`, and never its circuit.
schematic_view_actions_test = analysistest.make(
    _view_actions_impl,
    attrs = {
        # Basenames of files that must NOT be inputs of the view action.
        "absent_inputs": attr.string_list(),
        # Arguments that each action is run with.
        "arguments": attr.string_list(),
        # When True, asserts no `--child=` or `--module*` flag is passed.
        "forbid_hierarchy": attr.bool(),
        # Basenames of files that each action reads.
        "inputs": attr.string_list(),
    },
)

def _no_child_scenes_in_circuit_impl(ctx):
    env = analysistest.begin(ctx)
    actions = analysistest.target_actions(env)
    front_end = [a for a in actions if a.mnemonic == "LedareSchiDeclarations"]
    finish = [a for a in actions if a.mnemonic == "LedareScriptCircuit"]
    asserts.equals(env, 1, len(front_end), "one front-end declarations action")
    asserts.equals(env, 1, len(finish), "one finish circuit action")
    for action in front_end + finish:
        inputs = sorted([f.basename for f in action.inputs.to_list() if not f.is_directory])
        for name in ctx.attr.forbidden_inputs:
            asserts.false(
                env,
                name in inputs,
                "%s (%s) must not depend on child view input %s: %s" % (action.mnemonic, ctx.attr.target_under_test.label, name, inputs),
            )
    return analysistest.end(env)

_no_child_scenes_in_circuit_test = analysistest.make(
    _no_child_scenes_in_circuit_impl,
    attrs = {
        "forbidden_inputs": attr.string_list(),
    },
)

def schematic_view_analysis_tests(name):
    """Tests the view's actions of leaf blocks, a hierarchical block and its variant.

    Verifies:
    - `:latch` on sky130A and `:latch_short` on gf180mcuD (leaf blocks) gain no
      hierarchy flags or extra inputs;
    - `:hier_top` and its variant `:hier_top_v2` on sky130A receive all drawn
      children's and grandchildren's files transitively, pass `--module-reason`
      and `--module-declarations` for the script child without adding its
      `.schi.star` source, and embed `:sub_leaf` once;
    - `:hier_top_sky130A_schematic_circuit` (`LedareSchiDeclarations` and
      `LedareScriptCircuit`) gains no child scene, declarations, or `.schi`
      inputs.

    Args:
      name: The test suite's name.
    """
    pkg = "//ledare/tests/schematic_view_test"
    schematic_view_actions_test(
        name = name + "_block",
        target_under_test = ":latch_sky130A_schematic_view",
        arguments = ["--title=latch", "--pdk=sky130A"],
        forbid_hierarchy = True,
        inputs = [
            "latch.schi",
            "latch_sky130A_declarations.binpb",
            "latch_sky130A_scene.binpb",
        ],
    )
    schematic_view_actions_test(
        name = name + "_shared",
        target_under_test = ":latch_short_gf180mcuD_schematic_view",
        arguments = ["--title=latch_short", "--pdk=gf180mcuD"],
        forbid_hierarchy = True,
        inputs = [
            "latch.schi",
            "latch_short_gf180mcuD_declarations.binpb",
            "latch_short_gf180mcuD_scene.binpb",
        ],
    )
    hier_args = [
        "--pdk=sky130A",
        "--child=leaf=%s:sub_leaf" % pkg,
        "--child=mid=%s:sub_mid" % pkg,
        "--child=scripted=%s:script_stub" % pkg,
        "--module=%s:sub_leaf" % pkg,
        "--module-title=sub_leaf",
        "--module-probe-group=%s:sub_leaf@sky130A" % pkg,
        "--module=%s:sub_mid" % pkg,
        "--module-title=sub_mid",
        "--module-probe-group=%s:sub_mid@sky130A" % pkg,
        "--module-child=first=%s:sub_leaf" % pkg,
        "--module-child=second=%s:sub_leaf_wide" % pkg,
        "--module=%s:sub_leaf_wide" % pkg,
        "--module-title=sub_leaf_wide",
        "--module-probe-group=%s:sub_leaf_wide@sky130A" % pkg,
        "--module=%s:script_stub" % pkg,
        "--module-title=script_stub",
        "--module-reason=Cannot open: its schematic is a script (script_stub.schi.star), which states no drawing.",
    ]
    hier_child_inputs = [
        "hier_top.schi",
        "script_stub_sky130A_declarations.binpb",
        "sub_leaf.schi",
        "sub_leaf_sky130A_declarations.binpb",
        "sub_leaf_sky130A_scene.binpb",
        "sub_leaf_wide_sky130A_declarations.binpb",
        "sub_leaf_wide_sky130A_scene.binpb",
        "sub_mid.schi",
        "sub_mid_sky130A_declarations.binpb",
        "sub_mid_sky130A_scene.binpb",
    ]
    script_absent = [
        "script_stub.schi.star",
    ]
    schematic_view_actions_test(
        name = name + "_hierarchy",
        target_under_test = ":hier_top_sky130A_schematic_view",
        absent_inputs = script_absent,
        arguments = ["--title=hier_top"] + hier_args,
        inputs = [
            "hier_top_sky130A_declarations.binpb",
            "hier_top_sky130A_scene.binpb",
        ] + hier_child_inputs,
    )
    schematic_view_actions_test(
        name = name + "_hierarchy_variant",
        target_under_test = ":hier_top_v2_sky130A_schematic_view",
        absent_inputs = script_absent,
        arguments = ["--title=hier_top_v2"] + hier_args,
        inputs = [
            "hier_top_v2_sky130A_declarations.binpb",
            "hier_top_v2_sky130A_scene.binpb",
        ] + hier_child_inputs,
    )
    _no_child_scenes_in_circuit_test(
        name = name + "_circuit_isolated",
        target_under_test = ":hier_top_sky130A_schematic_circuit",
        forbidden_inputs = [
            "sub_mid_sky130A_scene.binpb",
            "sub_mid_sky130A_declarations.binpb",
            "sub_mid.schi",
            "sub_leaf_sky130A_scene.binpb",
            "sub_leaf_sky130A_declarations.binpb",
            "sub_leaf.schi",
            "sub_leaf_wide_sky130A_scene.binpb",
            "sub_leaf_wide_sky130A_declarations.binpb",
            "script_stub_sky130A_declarations.binpb",
            "script_stub.schi.star",
        ],
    )
    native.test_suite(
        name = name,
        tests = [
            ":" + name + "_block",
            ":" + name + "_shared",
            ":" + name + "_hierarchy",
            ":" + name + "_hierarchy_variant",
            ":" + name + "_circuit_isolated",
        ],
    )
