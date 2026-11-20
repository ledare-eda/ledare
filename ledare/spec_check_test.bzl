"""Analysis tests of a spec check: its reports and its simulations, which
rules build from the block's LedareBlockInfo, of a Python spec and of a spec
of data, the runner's; and of the symmetry test's simulations, which
`spec_simulations_test` tests too."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ledare/spec:simulation.bzl", "SimulationsInfo")
load(":users.bzl", "USERS")

visibility(USERS)

def _absent(env, target, action, flags):
    """Asserts that `action` has no argument of any of `flags`."""
    for flag in flags:
        found = [argument for argument in action.argv if argument.startswith(flag + "=")]
        asserts.equals(env, [], found, "%s's %s has no %s" % (target.label, action.mnemonic, flag))

def _passed(argv, lead, path):
    """The arguments of `argv` that pass the file at `path`, a short path,
    after `lead`, a flag's `=` and any prefix included: by its path in the
    execution root, a source file's, or under bazel-out."""
    return [
        argument
        for argument in argv
        if argument == lead + path or (argument.startswith(lead + "bazel-out/") and argument.endswith("/" + path))
    ]

def _reads(env, target, action, flag, path):
    """Asserts that `action` reads the file at `path`, a short path, or
    "<prefix>|<short path>" for a flag that passes it after a prefix, as
    `--type=<name>=` passes a type's description, and passes it once as
    `flag`."""
    prefix, _, path = path.rpartition("|")
    inputs = [file.short_path for file in action.inputs.to_list()]
    asserts.true(env, path in inputs, "%s's %s reads %s" % (target.label, action.mnemonic, path))
    asserts.equals(env, 1, len(_passed(action.argv, flag + "=" + prefix, path)), "%s's %s passes %s as %s" % (target.label, action.mnemonic, path, flag))

def _reads_hooks(env, target, action, path):
    """Asserts that `action`, of a block whose spec is data, reads its
    hooks' file, at `path`, a short path, and passes it as the spec,
    `--spec=ledare.spec.data_spec:<its path>` (block_info.bzl,
    `spec_arguments`)."""
    inputs = [file.short_path for file in action.inputs.to_list()]
    asserts.true(env, path in inputs, "%s's %s reads %s" % (target.label, action.mnemonic, path))
    asserts.equals(env, 1, len(_passed(action.argv, "--spec=ledare.spec.data_spec:", path)), "%s's %s passes %s as its spec" % (target.label, action.mnemonic, path))

def _one(env, target, actions, mnemonic):
    """The one action of `actions` of `mnemonic`, or None, asserting that
    there is one."""
    found = [action for action in actions if action.mnemonic == mnemonic]
    asserts.equals(env, 1, len(found), "%s has one %s" % (target.label, mnemonic))
    return found[0] if len(found) == 1 else None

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
            asserts.equals(env, 1, len(_passed(action.argv, flag + "=", path)), "%s passes %s as %s" % (target.label, path, flag))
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

    # A planning round per stage and one more, each one action, from the
    # block's provider.
    asserts.equals(env, ctx.attr.stages + 1, len(plans))
    asserts.equals(env, ctx.attr.stages + 1, len(merges))

    # Each stage's results, of its sessions that simulate with the PDK's
    # models and of those that simulate with the models that deal mismatch.
    asserts.equals(env, ctx.attr.stages, len(target[SimulationsInfo].results))
    asserts.equals(env, ctx.attr.stages, len(target[SimulationsInfo].mismatch_results))

    # The last round's planning reads every stage's results, of the sessions
    # that simulate with either models, by their flags.
    info = target[SimulationsInfo]
    for plan in plans[-1:]:
        inputs = plan.inputs.to_list()
        for flag, results in (("--simulation-results", info.results), ("--simulation-mismatch-results", info.mismatch_results)):
            for result in results:
                asserts.true(env, flag + "=" + result.path in plan.argv, "%s's last round plans with %s %s" % (target.label, flag, result.short_path))
                asserts.true(env, result in inputs, "%s's last round reads %s" % (target.label, result.short_path))

    for plan in plans:
        for argument in ctx.attr.arguments:
            asserts.true(env, argument in plan.argv, "%s plans with %s" % (target.label, argument))
        _absent(env, target, plan, ctx.attr.absent)
        for flag, path in ctx.attr.files.items():
            _reads(env, target, plan, flag, path)
        if ctx.attr.spec_hooks:
            _reads_hooks(env, target, plan, ctx.attr.spec_hooks)
    return analysistest.end(env)

# Tests that `target_under_test`, a pool of simulations (a spec check's
# `<check>_simulations` of a Python spec, or the symmetry test's), plans in
# the stages that its block's schedule gives, with `arguments` and
# `files`, a dict from flag to the short path of the file that it names,
# and none of the flags of `absent`; of a block whose spec is data, with
# the short path of its hooks' file, `spec_hooks`, as its spec.
spec_simulations_test = analysistest.make(
    _spec_simulations_test_impl,
    attrs = {
        "absent": attr.string_list(),
        "arguments": attr.string_list(mandatory = True),
        "files": attr.string_dict(mandatory = True),
        "spec_hooks": attr.string(),
        "stages": attr.int(default = 1),
    },
)

def _runner_simulations_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    actions = analysistest.target_actions(env)
    info = target[SimulationsInfo]

    # What only Python builds of the block, from its provider, with
    # `arguments` and `files`, and none of the flags of `absent`.
    block = _one(env, target, actions, "LedareBlockUnderTest")
    plan = _one(env, target, actions, "LedareRunnerPlan")
    extract = _one(env, target, actions, "LedareRunnerExtract")
    if not (block and plan and extract):
        return analysistest.end(env)
    for argument in ctx.attr.arguments:
        asserts.true(env, argument in block.argv, "%s builds its block under test with %s" % (target.label, argument))
    _absent(env, target, block, ctx.attr.absent)
    for flag, path in ctx.attr.files.items():
        _reads(env, target, block, flag, path)

    # The runner plans from it, and from the bench, the spec and their
    # descriptors, `data`, in the block's schedule's stages.
    (built,) = block.outputs.to_list()
    asserts.true(env, built in plan.inputs.to_list(), "%s plans from its block under test" % target.label)
    asserts.true(env, "--block=" + built.path in plan.argv, "%s plans with --block=%s" % (target.label, built.short_path))
    asserts.true(env, "--stages=%d" % ctx.attr.stages in plan.argv, "%s plans in %d stages" % (target.label, ctx.attr.stages))
    for argument in ctx.attr.plan_arguments:
        asserts.true(env, argument in plan.argv, "%s plans with %s" % (target.label, argument))
    for flag, path in ctx.attr.data.items():
        _reads(env, target, plan, flag, path)

    # A round per stage and one more, each gathered and merged, and each
    # stage's results, of its sessions that simulate with the PDK's models
    # and of those that simulate with the models that deal mismatch.
    for mnemonic in ("LedarePlan", "LedareMerge"):
        asserts.equals(env, ctx.attr.stages + 1, len([action for action in actions if action.mnemonic == mnemonic]), "%s's %s actions" % (target.label, mnemonic))
    asserts.equals(env, ctx.attr.stages, len(info.results))
    asserts.equals(env, ctx.attr.stages, len(info.mismatch_results))

    # A search advances between the stages, where the spec measures; where
    # it measures nothing, its planning writes their mark, and no type
    # answers a call.
    advances = [action for action in actions if action.mnemonic == "LedareRunnerAdvance"]
    asserts.equals(env, ctx.attr.stages if ctx.attr.measures else 0, len(advances), "%s's advances" % target.label)
    if not ctx.attr.measures:
        asserts.equals(env, [], [action.mnemonic for action in actions if action.mnemonic == "LedareMeasurementCalls"])
        asserts.equals(env, 1, len([argument for argument in plan.argv if argument.startswith("--checked=")]), "%s's planning writes the mark" % target.label)

    # Each call's extraction reads every stage's results, of the sessions
    # that simulate with either models, by their flags.
    inputs = extract.inputs.to_list()
    for flag, results in (("--results", info.results), ("--mismatch-results", info.mismatch_results)):
        for result in results:
            asserts.true(env, flag + "=" + result.path in extract.argv, "%s extracts with %s %s" % (target.label, flag, result.short_path))
            asserts.true(env, result in inputs, "%s's extraction reads %s" % (target.label, result.short_path))
    return analysistest.end(env)

# Tests that `target_under_test`, the pool of a spec check of a spec of
# data, the runner's (ledare/spec/simulation.bzl, `_runner_pool`), builds
# its block under test with `arguments` and `files`, a dict from flag to
# the short path of the file that it names, and none of the flags of
# `absent`; plans from it and from `data`, the same of the bench, the spec,
# their descriptors and the types' descriptions ("<prefix>|<short path>"
# for one passed after a prefix), with `plan_arguments`, in `stages`;
# advances between them where the spec `measures`; and extracts every
# stage's results.
spec_runner_simulations_test = analysistest.make(
    _runner_simulations_test_impl,
    attrs = {
        "absent": attr.string_list(),
        "arguments": attr.string_list(mandatory = True),
        "data": attr.string_dict(mandatory = True),
        "files": attr.string_dict(mandatory = True),
        "measures": attr.bool(default = False),
        "plan_arguments": attr.string_list(),
        "stages": attr.int(default = 1),
    },
)

def _runner_report_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    actions = [action for action in analysistest.target_actions(env) if action.mnemonic == "LedareRunnerReport"]
    reports = target[DefaultInfo].files.to_list()

    # An action per shard, each writing its report, which are the target's
    # files, which the test reads.
    asserts.equals(env, ctx.attr.shards, len(actions))
    asserts.equals(env, ctx.attr.shards, len(reports))
    for index, action in enumerate(actions):
        outputs = action.outputs.to_list()
        asserts.equals(env, 1, len(outputs))
        asserts.true(env, outputs[0] in reports, "%s's shard %d writes one of its reports" % (target.label, index))
        for argument in ctx.attr.arguments + [
            "--shard-index=%d" % index,
            "--shard-count=%d" % ctx.attr.shards,
            "--out=" + outputs[0].path,
        ]:
            asserts.true(env, argument in action.argv, "%s reports with %s" % (target.label, argument))
        _absent(env, target, action, ctx.attr.absent)
        for entry in ctx.attr.files:
            flag, _, path = entry.partition("=")
            _reads(env, target, action, flag, path)
    return analysistest.end(env)

# Tests that `target_under_test`, a spec check's `<check>_report` of a spec
# of data, reports in `shards` actions of the runner, each with `arguments`
# and the files of `files` ("<flag>=<short path>", or
# "<flag>=<prefix>|<short path>" for one passed after a prefix, in any
# order: its block under test, the pool's plan, results and extractions,
# the bench, the spec, their descriptors and the types' descriptions), and
# none of the flags of `absent`, and writing its report.
spec_runner_report_test = analysistest.make(
    _runner_report_test_impl,
    attrs = {
        "absent": attr.string_list(),
        "arguments": attr.string_list(mandatory = True),
        "files": attr.string_list(mandatory = True),
        "shards": attr.int(default = 1),
    },
)

def _measures_nothing_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    actions = analysistest.target_actions(env)
    (plan,) = [action for action in actions if action.mnemonic == "LedareRunnerPlan"]

    # Its planning checks the bench and the spec against the block, and
    # writes their mark, its one output, given no type and no requests.
    checked = [argument.removeprefix("--checked=") for argument in plan.argv if argument.startswith("--checked=")]
    asserts.equals(env, [output.path for output in plan.outputs.to_list()], checked, "%s's planning writes the mark alone" % target.label)
    asserts.equals(env, [], [argument for argument in plan.argv if argument.startswith(("--type=", "--requests="))], "%s's planning names no type" % target.label)

    # No type answers a call, and no search advances.
    asserts.equals(env, [], [action.mnemonic for action in actions if action.mnemonic in ("LedareMeasurementCalls", "LedareRunnerAdvance")])

    # The rounds take the mark, so that the check runs its planning.
    (first,) = [action for action in actions if action.mnemonic == "LedarePlan"][:1]
    asserts.true(env, checked[0] in [found.path for found in first.inputs.to_list()], "%s's first round takes the mark" % target.label)
    return analysistest.end(env)

# Tests that `target_under_test`, the pool of a spec check of a spec of data
# that measures nothing, whose bench instantiates no type, checks its files
# in its planning and writes their mark, which its rounds take, and plans no
# call (decisions/specs.md, "A spec of data that measures nothing plans no
# simulation, ...").
spec_measures_nothing_test = analysistest.make(_measures_nothing_test_impl)

def _measures_nothing_report_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    reports = [action for action in analysistest.target_actions(env) if action.mnemonic == "LedareRunnerReport"]

    # The runner reports it, a shard an action, as any spec of data, on no
    # type.
    asserts.equals(env, len(target[DefaultInfo].files.to_list()), len(reports))
    for action in reports:
        asserts.equals(env, [], [argument for argument in action.argv if argument.startswith("--type=")], "%s reports on no type" % target.label)
    return analysistest.end(env)

# Tests that `target_under_test`, the reports of a spec check of a spec of
# data that measures nothing, are the runner's, of no type.
spec_measures_nothing_report_test = analysistest.make(_measures_nothing_report_test_impl)
