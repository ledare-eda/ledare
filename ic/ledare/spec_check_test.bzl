"""Analysis tests of a spec check: its arguments and its simulations, which
rules build from the block's LedareBlockInfo."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ic/ledare/spec:simulation.bzl", "SimulationsInfo")

def _spec_arguments_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    writes = [action for action in analysistest.target_actions(env) if action.mnemonic == "FileWrite"]
    asserts.equals(env, 1, len(writes))
    asserts.equals(env, ctx.attr.arguments, writes[0].content.splitlines())

    # The test gets every file that its arguments name.
    runfiles = [file.short_path for file in target[DefaultInfo].default_runfiles.files.to_list()]
    for argument in ctx.attr.arguments:
        flag, _, path = argument.partition("=")
        if flag in ("--parameters-file", "--requirements-file", "--extracted", "--lvs", "--simulation-manifest", "--simulation-results"):
            asserts.true(env, path.removeprefix("_main/") in runfiles, "%s's runfiles have %s" % (target.label, path))
    return analysistest.end(env)

# Tests that `target_under_test`, a spec check's `<check>_arguments`, writes
# `arguments`, one a line, and has the files that they name in its
# runfiles.
spec_arguments_test = analysistest.make(
    _spec_arguments_test_impl,
    attrs = {"arguments": attr.string_list(mandatory = True)},
)

def _spec_simulations_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    actions = analysistest.target_actions(env)
    plans = [action for action in actions if action.mnemonic == "LedarePlan"]
    merges = [action for action in actions if action.mnemonic == "LedareMerge"]

    # A planning round per stage and one more, each in the schedule's
    # batches, from the block's provider.
    asserts.equals(env, (ctx.attr.stages + 1) * ctx.attr.planning_batches, len(plans))
    asserts.equals(env, ctx.attr.stages + 1, len(merges))
    asserts.equals(env, ctx.attr.stages, len(target[SimulationsInfo].results))
    for plan in plans:
        for argument in ctx.attr.arguments:
            asserts.true(env, argument in plan.argv, "%s plans with %s" % (target.label, argument))
        inputs = [file.short_path for file in plan.inputs.to_list()]
        for flag, path in ctx.attr.files.items():
            asserts.true(env, path in inputs, "%s plans with %s" % (target.label, path))

            # By its path in the execution root: a source file's, or under
            # bazel-out.
            passed = [
                argument
                for argument in plan.argv
                if argument == flag + "=" + path or (argument.startswith(flag + "=bazel-out/") and argument.endswith("/" + path))
            ]
            asserts.equals(env, 1, len(passed), "%s passes %s as %s" % (target.label, path, flag))
    return analysistest.end(env)

# Tests that `target_under_test`, a spec check's `<check>_simulations`,
# plans in the stages and batches that its block's schedule gives, with
# `arguments` and `files`, a dict from flag to the short path of the file
# that it names.
spec_simulations_test = analysistest.make(
    _spec_simulations_test_impl,
    attrs = {
        "arguments": attr.string_list(mandatory = True),
        "files": attr.string_dict(mandatory = True),
        "planning_batches": attr.int(default = 1),
        "stages": attr.int(default = 1),
    },
)
