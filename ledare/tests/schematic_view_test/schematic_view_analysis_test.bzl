"""Analysis tests of `name_<pdk>_schematic_view`: the actions that write a
drawn schematic's view, of a block, of one that shares its file, and of a
variant (ledare/tests/schi_geometry_test's)."""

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
        for argument in ctx.attr.arguments:
            asserts.true(env, argument in argv, "%s is run with %s: %s" % (action, argument, argv))
        outputs = [f.basename for f in action.outputs.to_list()]
        if "--fragment" in argv:
            fragments += 1
            asserts.equals(env, [stem + "_fragment.html"], outputs)
        else:
            asserts.equals(env, [stem + ".html"], outputs)

        # The circuit is no input: a view waits for no finish, and an
        # intent's reason reruns the view alone.
        asserts.false(env, stem.removesuffix("_schematic_view") + "_schematic_circuit.binpb" in inputs)
    asserts.equals(env, 1, fragments, "one action writes the fragment")
    return analysistest.end(env)

# Tests that `target_under_test`, a `name_<pdk>_schematic_view`, runs the
# view's program twice, for its page and its fragment, each with
# `arguments` and reading `inputs`, and never its circuit.
schematic_view_actions_test = analysistest.make(
    _view_actions_impl,
    attrs = {
        # Arguments that each action is run with.
        "arguments": attr.string_list(),
        # Basenames of files that each action reads.
        "inputs": attr.string_list(),
    },
)

def schematic_view_analysis_tests(name):
    """Tests the view's actions of `:latch` and of `:latch_short`.

    `:latch` on sky130A, and `:latch_short`, which shares its file, on
    gf180mcuD.

    Args:
      name: The test suite's name.
    """
    schematic_view_actions_test(
        name = name + "_block",
        target_under_test = ":latch_sky130A_schematic_view",
        arguments = ["--title=latch", "--pdk=sky130A"],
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
        inputs = [
            "latch.schi",
            "latch_short_gf180mcuD_declarations.binpb",
            "latch_short_gf180mcuD_scene.binpb",
        ],
    )
    native.test_suite(
        name = name,
        tests = [
            ":" + name + "_block",
            ":" + name + "_shared",
        ],
    )
