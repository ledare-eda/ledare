"""Analysis tests of a spec check: its reports and its simulations, which
rules build from the block's LedareBlockInfo; and of the symmetry test's
simulations, which `spec_simulations_test` tests too."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ic/ledare/spec:simulation.bzl", "SimulationsInfo")
load(":users.bzl", "USERS")

visibility(USERS)

def _absent(env, target, action, flags):
    """Asserts that `action` has no argument of any of `flags`."""
    for flag in flags:
        found = [argument for argument in action.argv if argument.startswith(flag + "=")]
        asserts.equals(env, [], found, "%s's %s has no %s" % (target.label, action.mnemonic, flag))

def _spec_report_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    actions = [action for action in analysistest.target_actions(env) if action.mnemonic == "LedareSpecReport"]
    reports = target[DefaultInfo].files.to_list()

    # An action per shard, each writing its report, which are the target's
    # files, which the test reads.
    asserts.equals(env, ctx.attr.shards, len(actions))
    asserts.equals(env, ctx.attr.shards, len(reports))
    for index, action in enumerate(actions):
        outputs = action.outputs.to_list()
        asserts.equals(env, 1, len(outputs))
        asserts.true(env, outputs[0] in reports, "%s's shard %d writes one of its reports" % (target.label, index))

        # A message that prints a set of names prints it in one order.
        asserts.equals(env, "0", action.env.get("PYTHONHASHSEED"), "%s's shard %d's hash seed" % (target.label, index))
        for argument in ctx.attr.arguments + [
            "--input-paths",
            "--shard-index=%d" % index,
            "--shard-count=%d" % ctx.attr.shards,
            "--report=" + outputs[0].path,
        ]:
            asserts.true(env, argument in action.argv, "%s checks with %s" % (target.label, argument))
        _absent(env, target, action, ctx.attr.absent)

        # It reads every file that its arguments name, by its path in the
        # execution root: a source file's, or under bazel-out.
        inputs = [file.short_path for file in action.inputs.to_list()]
        for entry in ctx.attr.files:
            flag, _, path = entry.partition("=")
            asserts.true(env, path in inputs, "%s checks with %s" % (target.label, path))
            passed = [
                argument
                for argument in action.argv
                if argument == flag + "=" + path or (argument.startswith(flag + "=bazel-out/") and argument.endswith("/" + path))
            ]
            asserts.equals(env, 1, len(passed), "%s passes %s as %s" % (target.label, path, flag))
    return analysistest.end(env)

# Tests that `target_under_test`, a spec check's `<check>_report`, checks
# the spec in `shards` actions, each with `arguments` and the files of
# `files` ("<flag>=<short path>", in any order), and none of the flags of
# `absent`, and writing its report.
spec_report_test = analysistest.make(
    _spec_report_test_impl,
    attrs = {
        "absent": attr.string_list(),
        "arguments": attr.string_list(mandatory = True),
        "files": attr.string_list(mandatory = True),
        "shards": attr.int(default = 1),
    },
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

    # Each stage's results, of its sessions that simulate with the PDK's
    # models and of those that simulate with the models that deal mismatch.
    asserts.equals(env, ctx.attr.stages, len(target[SimulationsInfo].results))
    asserts.equals(env, ctx.attr.stages, len(target[SimulationsInfo].mismatch_results))

    # The last round's planning reads every stage's results, of the sessions
    # that simulate with either models, by their flags.
    info = target[SimulationsInfo]
    for plan in plans[-ctx.attr.planning_batches:]:
        inputs = plan.inputs.to_list()
        for flag, results in (("--simulation-results", info.results), ("--simulation-mismatch-results", info.mismatch_results)):
            for result in results:
                asserts.true(env, flag + "=" + result.path in plan.argv, "%s's last round plans with %s %s" % (target.label, flag, result.short_path))
                asserts.true(env, result in inputs, "%s's last round reads %s" % (target.label, result.short_path))

    for plan in plans:
        for argument in ctx.attr.arguments:
            asserts.true(env, argument in plan.argv, "%s plans with %s" % (target.label, argument))
        _absent(env, target, plan, ctx.attr.absent)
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

# Tests that `target_under_test`, a pool of simulations (a spec check's
# `<check>_simulations`, or the symmetry test's), plans in the stages and
# batches that its block's schedule gives, with `arguments` and `files`, a
# dict from flag to the short path of the file that it names, and none of
# the flags of `absent`.
spec_simulations_test = analysistest.make(
    _spec_simulations_test_impl,
    attrs = {
        "absent": attr.string_list(),
        "arguments": attr.string_list(mandatory = True),
        "files": attr.string_dict(mandatory = True),
        "planning_batches": attr.int(default = 1),
        "stages": attr.int(default = 1),
    },
)
