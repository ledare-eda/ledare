# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests of a spec check: its reports and its simulations, the
runner's, which rules build from the block's LedareBlockInfo; and of the
sign-off checks' pools, as the symmetry test's simulations
(`spec_simulations_test`)."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ledare/spec:simulation.bzl", "SimulationsInfo")
load(":internal.bzl", "INTERNAL")
load(":layout_check_test.bzl", "counted")

visibility(INTERNAL)

PoolActionsInfo = provider(
    doc = """Every action of a pool: of each of its rounds, from the first,
of each stage's results and of the solver target in the stage's
configuration, then the pool's own target's.""",
    fields = {"actions": "The actions, the first round's first."},
)

# The attributes by which a pool's target reaches its rounds and its
# stages' results (ledare/spec/simulation.bzl, `_pool_targets`), and a
# stage's results the solver target.
_POOL_EDGES = ["previous", "solved", "_solve"]

def _pool_actions_impl(target, ctx):
    found = []
    for attribute in _POOL_EDGES:
        value = getattr(ctx.rule.attr, attribute, None)
        for dependency in (value if type(value) == "list" else [value] if value else []):
            if PoolActionsInfo in dependency:
                found += dependency[PoolActionsInfo].actions
    return [PoolActionsInfo(actions = found + target.actions)]

# Every action of a pool, which is a target of each round, its last the
# pool's own (`all_actions`); any other target's own.
pool_actions = aspect(
    implementation = _pool_actions_impl,
    attr_aspects = _POOL_EDGES,
)

def all_actions(env):
    """The actions of the target under test, of each round of a pool.

    Args:
      env: The analysis test's environment, of a rule made with
        `extra_target_under_test_aspects = [pool_actions]`.

    Returns:
      Its actions, a pool's every round's (`PoolActionsInfo`).
    """
    return analysistest.target_under_test(env)[PoolActionsInfo].actions

def _absent(env, target, action, flags):
    """Asserts that `action` has no argument of any of `flags`."""
    for flag in flags:
        found = [argument for argument in action.argv if argument.startswith(flag + "=")]
        asserts.equals(env, [], found, "%s's %s has no %s" % (target.label, action.mnemonic, flag))

def _absent_inputs(env, target, actions, words):
    """Asserts that no input of `actions` holds any of `words`.

    An input is a file of the action, its program's runfiles among them, by
    its short path.
    """
    for action in actions:
        for word in words:
            found = [f.short_path for f in action.inputs.to_list() if word in f.short_path]
            asserts.equals(env, [], found, "%s's %s has no input with %r" % (target.label, action.mnemonic, word))

def estimate_inputs(action):
    """The inputs of `action` that are an extraction's files of estimates.

    Of an exceptions extraction, `<name>_exceptions_extract/`: a file of
    what a target takes of a kind of Ledare's estimates on a process,
    `<kind>_estimates.binpb`, or of the reasons that a reader reads,
    `estimates_<reader>.binpb`; by their short paths, sorted.
    """
    return sorted([
        file.short_path
        for file in action.inputs.to_list()
        if "_exceptions_extract/" in file.short_path and (file.basename.endswith("_estimates.binpb") or file.basename.startswith("estimates_"))
    ])

def _reads_no_estimates(env, target, actions):
    """Asserts that no action of `actions` reads an extraction's file of estimates."""
    for action in actions:
        asserts.equals(env, [], estimate_inputs(action), "%s's %s reads no extraction's file of estimates" % (target.label, action.mnemonic))

def _passed(argv, lead, path):
    """The arguments of `argv` that pass the file at `path` after `lead`.

    `path` is a short path, and `lead` a flag's `=` and any prefix included.
    An argument passes the file by its path in the execution root, a source
    file's, or under bazel-out.
    """
    return [
        argument
        for argument in argv
        if argument == lead + path or (argument.startswith(lead + "bazel-out/") and argument.endswith("/" + path))
    ]

def _reads(env, target, action, flag, path, count = 1):
    """Asserts that `action` reads the file at `path` and passes it `count` times as `flag`.

    `path` is a short path, or "<prefix>|<short path>" for a flag that passes
    it after a prefix, as `--type=<name>=` passes a type's description. A
    short path names a file in each configuration that it is built in, as
    the solver target's results of each stage of a pool, of which an action
    passes each.
    """
    prefix, _, path = path.rpartition("|")
    inputs = [file.short_path for file in action.inputs.to_list()]
    asserts.true(env, path in inputs, "%s's %s reads %s" % (target.label, action.mnemonic, path))
    asserts.equals(env, count, len(_passed(action.argv, flag + "=" + prefix, path)), "%s's %s passes %s as %s %d times" % (target.label, action.mnemonic, path, flag, count))

def _reads_file(env, target, action, flag, dep):
    """Asserts that `action` reads `dep`'s single file and passes its execution path as `flag`."""
    dep_files = dep[DefaultInfo].files.to_list()
    asserts.equals(env, 1, len(dep_files), "%s's %s target %s has one file" % (target.label, flag, dep.label))
    if len(dep_files) != 1:
        return
    expected = dep_files[0]
    input_paths = [file.path for file in action.inputs.to_list()]
    asserts.true(env, expected.path in input_paths, "%s's %s reads %s" % (target.label, action.mnemonic, expected.path))
    passed = [argument for argument in action.argv if argument == flag + "=" + expected.path]
    asserts.equals(env, 1, len(passed), "%s's %s passes %s as %s" % (target.label, action.mnemonic, expected.path, flag))

def _one(env, target, actions, mnemonic):
    """The one action of `actions` of `mnemonic`, or None.

    Asserts that there is one.
    """
    found = [action for action in actions if action.mnemonic == mnemonic]
    asserts.equals(env, 1, len(found), "%s has one %s" % (target.label, mnemonic))
    return found[0] if len(found) == 1 else None

def _spec_simulations_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    actions = all_actions(env)
    plans = [action for action in actions if action.mnemonic == "LedarePlan"]
    compiles = [action for action in actions if action.mnemonic == "LedareCompile"]

    # A planning round per stage and one more, each one action, from the
    # block's provider; the PDK's compile program of each round but the
    # last, which plans nothing.
    asserts.equals(env, ctx.attr.stages + 1, len(plans))
    asserts.equals(env, ctx.attr.stages, len(compiles))
    asserts.equals(env, [], [action.mnemonic for action in actions if action.mnemonic == "LedareMerge"])

    # Each stage's results of each of the simulator's sets, and its index
    # and simulations.
    info = target[SimulationsInfo]
    asserts.equals(env, [ctx.attr.stages] * len(info.results), [len(found.directories) for found in info.results])
    asserts.true(env, len(info.results) > 0, "%s has a set's results" % target.label)
    asserts.equals(env, ctx.attr.stages, len(info.compiled))
    asserts.equals(env, ctx.attr.stages, len(info.simulations))

    # The last round's planning reads every stage's results of every set,
    # index and simulations, by their flags.
    for plan in plans[-1:]:
        inputs = plan.inputs.to_list()
        for found in info.results:
            for result in found.directories:
                flag = "--simulation-results=" + found.set
                asserts.true(env, flag + "=" + result.path in plan.argv, "%s's last round plans with %s %s" % (target.label, flag, result.short_path))
                asserts.true(env, result in inputs, "%s's last round reads %s" % (target.label, result.short_path))
        for flag, given in (("--simulation-compiled", info.compiled), ("--simulation-simulations", info.simulations)):
            for found in given:
                asserts.true(env, flag + "=" + found.path in plan.argv, "%s's last round plans with %s %s" % (target.label, flag, found.short_path))
                asserts.true(env, found in inputs, "%s's last round reads %s" % (target.label, found.short_path))

    # What the first round publishes of the pool's entries, the
    # electromigration check's pool's alone: its planning action's output,
    # which every later round carries to the pool's SimulationsInfo, a round
    # that is copied too, as none plans it again (proposals/done/looks.md, step 7).
    published = [
        (index, argument.removeprefix("--simulation-entries-out="))
        for index, plan in enumerate(plans)
        for argument in plan.argv
        if argument.startswith("--simulation-entries-out=")
    ]
    if ctx.attr.entries:
        path = "%s/%s/entries.binpb" % (target.label.package, target.label.name)
        asserts.equals(env, [0], [index for index, _ in published], "%s publishes its entries in its first round alone" % target.label)
        asserts.true(env, info.entries != None, "%s's SimulationsInfo carries its entries" % target.label)
        if published and info.entries:
            asserts.equals(env, path, info.entries.short_path)
            asserts.equals(env, info.entries.path, published[0][1], "%s's first round writes the entries that its pool carries" % target.label)
            asserts.true(env, info.entries in plans[0].outputs.to_list(), "%s's first round declares its entries" % target.label)
            asserts.true(env, info.entries in target[DefaultInfo].files.to_list(), "%s's outputs hold its entries" % target.label)
        for plan in plans[1:]:
            asserts.equals(env, [], [found.short_path for found in plan.outputs.to_list() if found.basename == "entries.binpb"], "%s's later rounds declare no entries" % target.label)
    else:
        asserts.equals(env, [], published, "%s publishes no entries" % target.label)
        asserts.equals(env, None, info.entries, "%s's SimulationsInfo carries no entries" % target.label)

    for plan in plans:
        for argument in ctx.attr.arguments:
            asserts.true(env, argument in plan.argv, "%s plans with %s" % (target.label, argument))
        _absent(env, target, plan, ctx.attr.absent)
        for flag, path in ctx.attr.files.items():
            _reads(env, target, plan, flag, path)
        for flag, dep in ctx.attr.file_targets.items():
            _reads_file(env, target, plan, flag, dep)
    return analysistest.end(env)

# Tests that `target_under_test`, a pool of simulations of a sign-off
# check's, as the symmetry test's, plans in the stages that its block's
# schedule gives, with `arguments` and
# `files`, a dict from flag to the short path of the file that it names,
# `file_targets`, a dict from flag to a single-file target checked by
# execution path, and none of the flags of `absent`; and that it publishes
# its entries in its first round, which its SimulationsInfo carries, where
# `entries`, and none where not.
spec_simulations_test = analysistest.make(
    _spec_simulations_test_impl,
    extra_target_under_test_aspects = [pool_actions],
    attrs = {
        "absent": attr.string_list(),
        "arguments": attr.string_list(mandatory = True),
        "entries": attr.bool(default = False),
        "file_targets": attr.string_keyed_label_dict(allow_files = True),
        "files": attr.string_dict(mandatory = True),
        "stages": attr.int(default = 1),
    },
)

def _results_arguments(action):
    """The arguments of `action` that name a pool's results' directories, in order."""
    return [
        argument
        for argument in action.argv
        if argument.startswith("--results=")
    ]

def _results_inputs(action):
    """The inputs of `action` that are a stage's results' directories, by path, sorted."""
    return sorted([
        file.path
        for file in action.inputs.to_list()
        if file.is_directory and "/sessions/solve/" in file.path
    ])

def _stale_inputs(action):
    """The stamps of a removal of stale results that `action` takes, by path, sorted."""
    return sorted([file.path for file in action.inputs.to_list() if file.basename.endswith(".stale_removed")])

def _answers(env, target, actions):
    """Asserts what each answering action of a pool reads of its results.

    Each `LedareMeasurementCalls` answers a file of calls that the first
    round's planning, an advance or the extraction wrote: one of the first
    round's takes no results' directory, no `--results=<set>=<directory>`
    and no stamp of a removal of stale results, so
    that its key is as it was; one of an advance's or the extraction's
    takes the very arguments that name the results' directories that the
    action that wrote its calls takes, in their order, those directories,
    and the stamps of their stale results' removal: an advance's, and of
    the extraction, which takes them through the last round's plan, every
    stage's (decisions/specs.md, "A spec check's extractions, a search's
    advances and a spec view's show calls name each analysis's plot ...").

    Returns:
      How many answers it checked of each kind, a dict of `first`,
      `advance` and `extraction`.
    """
    writers = {}
    for action in actions:
        if action.mnemonic in ("LedareRunnerPlan", "LedareRunnerAdvance", "LedareRunnerExtract"):
            for output in action.outputs.to_list():
                writers[output.path] = action
    every_stamp = sorted({
        output.path: None
        for action in actions
        for output in action.outputs.to_list()
        if output.basename.endswith(".stale_removed")
    }.keys())
    counted = {"advance": 0, "extraction": 0, "first": 0}
    for answer in [action for action in actions if action.mnemonic == "LedareMeasurementCalls"]:
        requests = [argument.removeprefix("--requests=") for argument in answer.argv if argument.startswith("--requests=")]
        asserts.equals(env, 1, len(requests), "%s's answer takes one file of calls" % target.label)
        if len(requests) != 1:
            continue
        writer = writers.get(requests[0])
        asserts.true(env, writer != None, "%s's answer of %s answers calls that its planning, an advance or its extraction wrote" % (target.label, requests[0]))
        if writer == None:
            continue
        what = "%s's answer of %s" % (target.label, requests[0])
        if writer.mnemonic == "LedareRunnerPlan":
            counted["first"] += 1
            asserts.equals(env, [], _results_arguments(answer), "%s names no results" % what)
            asserts.equals(env, [], _results_inputs(answer), "%s reads no results" % what)
            asserts.equals(env, [], _stale_inputs(answer), "%s waits for no removal of stale results" % what)
            continue
        counted["advance" if writer.mnemonic == "LedareRunnerAdvance" else "extraction"] += 1
        asserts.equals(env, _results_arguments(writer), _results_arguments(answer), "%s names its writer's results in its order" % what)
        asserts.true(env, len(_results_arguments(answer)) > 0, "%s names results" % what)
        asserts.equals(env, _results_inputs(writer), _results_inputs(answer), "%s reads its writer's results" % what)
        stamps = _stale_inputs(writer) if writer.mnemonic == "LedareRunnerAdvance" else every_stamp
        asserts.equals(env, stamps, _stale_inputs(answer), "%s waits for the removal of its results' stale ones" % what)
        asserts.true(env, len(stamps) > 0, "%s waits for a removal of stale results" % what)
    return counted

def _runner_simulations_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    actions = all_actions(env)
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
    for flag, dep in ctx.attr.file_targets.items():
        _reads_file(env, target, block, flag, dep)

    # What the block takes of Ledare's estimates: of its extraction's files,
    # the block under test reads its mismatch's and its stress's on the
    # process alone, `taken_estimates` where the test names them, and passes
    # each once; and no other action of the pool reads one, nor an input
    # that holds any of `absent_inputs`.
    taken = estimate_inputs(block)
    asserts.equals(env, ["mismatch_estimates.binpb", "stress_estimates.binpb"], [path.rpartition("/")[2] for path in taken], "%s's block under test reads the extraction's files of a mismatch and a stress alone" % target.label)
    asserts.equals(env, 1, len({path.rpartition("/")[0]: None for path in taken}), "%s's block under test reads one process's files of estimates" % target.label)
    if ctx.attr.taken_estimates:
        asserts.equals(env, sorted(ctx.attr.taken_estimates), taken, "%s's block under test reads its target's files of estimates" % target.label)
    for path in taken:
        _reads(env, target, block, "--taken-estimates", path)
    given = [argument for argument in block.argv if argument.startswith("--taken-estimates=")]
    asserts.equals(env, len(taken), len(given), "%s's block under test takes the estimates' files alone" % target.label)
    _reads_no_estimates(env, target, [
        action
        for action in actions
        if action.mnemonic != "LedareBlockUnderTest"
    ])
    _absent_inputs(env, target, actions, ctx.attr.absent_inputs)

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

    # A round per stage and one more, each gathered, each but the last
    # compiled by the PDK's compile program, and each stage's results of
    # each of the simulator's sets.
    asserts.equals(env, ctx.attr.stages + 1, len([action for action in actions if action.mnemonic == "LedarePlan"]), "%s's LedarePlan actions" % target.label)
    asserts.equals(env, ctx.attr.stages, len([action for action in actions if action.mnemonic == "LedareCompile"]), "%s's LedareCompile actions" % target.label)
    asserts.equals(env, [ctx.attr.stages] * len(info.results), [len(found.directories) for found in info.results])

    # A search advances between the stages, where the spec measures; where
    # it measures nothing, its planning writes their mark, and no type
    # answers a call or compiles a deck.
    advances = [action for action in actions if action.mnemonic == "LedareRunnerAdvance"]
    asserts.equals(env, ctx.attr.stages if ctx.attr.measures else 0, len(advances), "%s's advances" % target.label)

    # Each advance writes the calls that ended failed, which its round's
    # planning alone reads.
    for advance in advances:
        failed = [output.path for output in advance.outputs.to_list() if output.basename == "failed.binpb"]
        asserts.equals(env, 1, len(failed), "%s's advance writes the calls that ended failed" % target.label)
        if len(failed) == 1:
            readers = [
                action
                for action in actions
                if action.mnemonic != "LedareRunnerAdvance" and action.argv and ("--failed=" + failed[0]) in action.argv
            ]
            asserts.equals(env, ["LedarePlan"], [action.mnemonic for action in readers], "%s's round reads the calls that ended failed" % target.label)
    asserts.equals(env, [], [action.mnemonic for action in actions if action.mnemonic == "LedareMeasurementCompile"])
    if not ctx.attr.measures:
        asserts.equals(env, [], [action.mnemonic for action in actions if action.mnemonic == "LedareMeasurementCalls"])
        asserts.equals(env, 1, len([argument for argument in plan.argv if argument.startswith("--checked=")]), "%s's planning writes the mark" % target.label)
    else:
        counted = _answers(env, target, actions)
        types = counted["first"]
        asserts.true(env, types > 0, "%s answers its first round's calls" % target.label)
        asserts.equals(env, {"advance": types * ctx.attr.stages, "extraction": types, "first": types}, counted, "%s answers each type's calls of each round and its extractions" % target.label)

        # Each round's gathering writes the stage's simulations of its
        # types' plans, which the PDK's compile program compiles.
        gathers = [action for action in actions if action.mnemonic == "LedarePlan"]
        for action in gathers:
            asserts.equals(env, 1, len([argument for argument in action.argv if argument.startswith("--simulation-simulations-out=")]), "%s's gathering writes its stage's simulations" % target.label)
            asserts.equals(env, [], [argument for argument in action.argv if argument.startswith("--simulation-requests-out=")], "%s's gathering writes no requests" % target.label)
        for action in [action for action in actions if action.mnemonic == "LedareCompile"]:
            for flag in ("--descriptor=", "--simulations=", "--compiled=", "--next-state=", "--plots=", "--cell-devices="):
                asserts.equals(env, 1, len([argument for argument in action.argv if argument.startswith(flag)]), "%s's compile action takes %s" % (target.label, flag))

    # Each call's extraction reads every stage's results of every set, and
    # each stage's index and simulations, by their flags.
    inputs = extract.inputs.to_list()
    for found in info.results:
        for result in found.directories:
            flag = "--results=" + found.set
            asserts.true(env, flag + "=" + result.path in extract.argv, "%s extracts with %s %s" % (target.label, flag, result.short_path))
            asserts.true(env, result in inputs, "%s's extraction reads %s" % (target.label, result.short_path))
    for flag, given in (("--compiled", info.compiled), ("--simulations", info.simulations)):
        for found in given:
            asserts.true(env, flag + "=" + found.path in extract.argv, "%s extracts with %s %s" % (target.label, flag, found.short_path))
            asserts.true(env, found in inputs, "%s's extraction reads %s" % (target.label, found.short_path))
    return analysistest.end(env)

# Tests that `target_under_test`, the pool of a spec check of a spec of
# data, the runner's (ledare/spec/simulation.bzl, `_runner_pool`), builds
# its block under test with `arguments` and `files`, a dict from flag to
# the short path of the file that it names, and none of the flags of
# `absent`, and with its extraction's files of a mismatch and a stress on
# the process, `taken_estimates` where given, by short paths, as
# `--taken-estimates`, and no other of the extraction's files, which no
# other action of the pool reads; no action of which has an input whose
# short path holds any of `absent_inputs`; plans from it and from `data`,
# the same of the bench, the spec,
# their descriptors and the types' descriptions ("<prefix>|<short path>"
# for one passed after a prefix), with `plan_arguments`, in `stages`;
# advances between them where the spec `measures`; and extracts every
# stage's results.
spec_runner_simulations_test = analysistest.make(
    _runner_simulations_test_impl,
    extra_target_under_test_aspects = [pool_actions],
    attrs = {
        "absent": attr.string_list(),
        "absent_inputs": attr.string_list(),
        "arguments": attr.string_list(mandatory = True),
        "data": attr.string_dict(mandatory = True),
        "file_targets": attr.string_keyed_label_dict(allow_files = True),
        "files": attr.string_dict(mandatory = True),
        "measures": attr.bool(default = False),
        "plan_arguments": attr.string_list(),
        "stages": attr.int(default = 1),
        "taken_estimates": attr.string_list(),
    },
)

def _runner_answers_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    counted = _answers(env, target, all_actions(env))
    types = ctx.attr.types
    asserts.equals(env, {"advance": types * ctx.attr.stages, "extraction": types, "first": types}, counted, "%s's answers of each kind" % target.label)
    return analysistest.end(env)

# Tests what each answering action of `target_under_test`, the pool of a
# spec check of a spec of data, of `types` measurement types and `stages`
# stages, reads of the pool's results (`_answers`): its first round's
# answers none, and each advance's and its extraction's the results'
# directories of the action that wrote its calls, in its order, and the
# stamps of their stale results' removal.
spec_runner_answers_test = analysistest.make(
    _runner_answers_test_impl,
    extra_target_under_test_aspects = [pool_actions],
    attrs = {
        "stages": attr.int(mandatory = True),
        "types": attr.int(mandatory = True),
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
        for entry, count in counted(ctx.attr.files).items():
            flag, _, path = entry.partition("=")
            _reads(env, target, action, flag, path, count)
    _reads_no_estimates(env, target, actions)
    _absent_inputs(env, target, actions, ctx.attr.absent_inputs)
    return analysistest.end(env)

# Tests that `target_under_test`, a spec check's `<check>_report` of a spec
# of data, reports in `shards` actions of the runner, each with `arguments`
# and the files of `files` ("<flag>=<short path>", or
# "<flag>=<prefix>|<short path>" for one passed after a prefix, in any
# order: its block under test, the pool's plan, results and extractions,
# the bench, the spec, their descriptors and the types' descriptions; each
# stage's results, which one short path names in each stage's configuration,
# with `#<stages>`, passed once a stage: `layout_check_test.bzl`'s `counted`),
# and
# none of the flags of `absent`, nor an extraction's file of estimates, nor
# an input whose short path holds any of `absent_inputs`, and writing its
# report.
spec_runner_report_test = analysistest.make(
    _runner_report_test_impl,
    attrs = {
        "absent": attr.string_list(),
        "absent_inputs": attr.string_list(),
        "arguments": attr.string_list(mandatory = True),
        "files": attr.string_list(mandatory = True),
        "shards": attr.int(default = 1),
    },
)

def _measures_nothing_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    actions = all_actions(env)
    (plan,) = [action for action in actions if action.mnemonic == "LedareRunnerPlan"]

    # Its planning checks the bench and the spec against the block, and
    # writes their mark, its one output, given no type and no requests.
    checked = [argument.removeprefix("--checked=") for argument in plan.argv if argument.startswith("--checked=")]
    asserts.equals(env, [output.path for output in plan.outputs.to_list()], checked, "%s's planning writes the mark alone" % target.label)
    asserts.equals(env, [], [argument for argument in plan.argv if argument.startswith(("--type=", "--requests=", "--inputs="))], "%s's planning names no type" % target.label)

    # No type answers a call, no deck compiler runs, and no search advances.
    asserts.equals(env, [], [action.mnemonic for action in actions if action.mnemonic in ("LedareMeasurementCalls", "LedareMeasurementCompile", "LedareRunnerAdvance")])

    # The rounds take the mark, so that the check runs its planning.
    (first,) = [action for action in actions if action.mnemonic == "LedarePlan"][:1]
    asserts.true(env, checked[0] in [found.path for found in first.inputs.to_list()], "%s's first round takes the mark" % target.label)
    return analysistest.end(env)

# Tests that `target_under_test`, the pool of a spec check of a spec of data
# that measures nothing, whose bench instantiates no type, checks its files
# in its planning and writes their mark, which its rounds take, and plans no
# call (decisions/specs.md, "A spec of data that measures nothing plans no
# simulation, ...").
spec_measures_nothing_test = analysistest.make(
    _measures_nothing_test_impl,
    extra_target_under_test_aspects = [pool_actions],
)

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
