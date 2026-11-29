# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests asserting that `_parameters_view` and `_block_proto_binary`
actions read compiled binary protos (for `collect_data`, never `.txtpb`) and
invoke no Python interpreter."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")

def _assert_no_python_actions(env, actions, label_prefix):
    for action in actions:
        py_inputs = [
            f.short_path
            for f in action.inputs.to_list()
            if f.extension in ("py", "pyc") or f.basename.startswith("python")
        ]
        asserts.equals(
            env,
            [],
            py_inputs,
            "%s action %s must not invoke Python" % (label_prefix, action.mnemonic),
        )

def _no_txtpb_inputs_impl(ctx):
    env = analysistest.begin(ctx)
    actions = analysistest.target_actions(env)
    collect_actions = [a for a in actions if a.mnemonic == "LedareParametersViewData"]
    asserts.equals(env, 1, len(collect_actions), "expected one LedareParametersViewData action")
    txtpb_inputs = [f.short_path for f in collect_actions[0].inputs.to_list() if f.extension == "txtpb"]
    asserts.equals(env, [], txtpb_inputs, "collect_data must read compiled .binpb files, never .txtpb")
    binpb_inputs = [f.short_path for f in collect_actions[0].inputs.to_list() if f.extension == "binpb"]
    asserts.true(env, len(binpb_inputs) > 0, "collect_data must receive compiled .binpb inputs")
    _assert_no_python_actions(env, actions, "parameters view")
    return analysistest.end(env)

def _no_python_binary_proto_impl(ctx):
    env = analysistest.begin(ctx)
    actions = analysistest.target_actions(env)
    bp_actions = [a for a in actions if a.mnemonic == ctx.attr.mnemonic]
    asserts.equals(env, 1, len(bp_actions), "expected one %s action" % ctx.attr.mnemonic)
    _assert_no_python_actions(env, actions, "binary proto")
    return analysistest.end(env)

no_txtpb_inputs_test = analysistest.make(_no_txtpb_inputs_impl)
no_python_binary_proto_test = analysistest.make(
    _no_python_binary_proto_impl,
    attrs = {"mnemonic": attr.string(default = "BinaryProto")},
)
