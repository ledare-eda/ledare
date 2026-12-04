# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What reaches a block's pool's actions of what it takes of Ledare's
estimates that the pool's planning reads: the actions of its answers
files, of the pool's programs and of the electromigration check's report,
which read its extraction's file of them, and its planning's and each of
the checks' report actions, which read those files, as analysis tests read
their arguments and inputs."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ledare:internal.bzl", "INTERNAL")
load("//ledare:ledare.bzl", "rules_for_tests")
load("//ledare:spec_check_test.bzl", "all_actions", "estimate_inputs", "pool_actions", "spec_simulations_test")
load("//ledare/spec:simulation.bzl", "channel_pool", "electromigration_pool")
load("//ledare/tests:pdks.bzl", "PDKS", "PDK_TARGETS")

visibility(INTERNAL)

def _pool_actions_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    actions = [action for action in all_actions(env) if action.mnemonic == ctx.attr.mnemonic]
    asserts.true(env, len(actions) > 0, "%s has a %s action" % (target.label, ctx.attr.mnemonic))
    for action in actions:
        for argument in ctx.attr.arguments:
            asserts.true(env, argument in action.argv, "%s's %s takes %s" % (target.label, action.mnemonic, argument))
        for words in ctx.attr.containing:
            found = [argument for argument in action.argv if words in argument]
            asserts.true(env, len(found) > 0, "%s's %s has an argument with %r" % (target.label, action.mnemonic, words))
        input_paths = [file.path for file in action.inputs.to_list()]
        for dep in ctx.attr.containing_files:
            dep_files = dep[DefaultInfo].files.to_list()
            asserts.equals(env, 1, len(dep_files), "%s's containing_files target %s has one file" % (target.label, dep.label))
            if len(dep_files) == 1:
                expected = dep_files[0]
                asserts.true(env, expected.path in input_paths, "%s's %s reads %s" % (target.label, action.mnemonic, expected.path))
                found = [argument for argument in action.argv if expected.path in argument]
                asserts.true(env, len(found) > 0, "%s's %s has an argument with %r" % (target.label, action.mnemonic, expected.path))
        for words in ctx.attr.absent:
            found = [argument for argument in action.argv if words in argument]
            asserts.equals(env, [], found, "%s's %s has no argument with %r" % (target.label, action.mnemonic, words))
        for words in ctx.attr.absent_inputs:
            found = [f.short_path for f in action.inputs.to_list() if words in f.short_path]
            asserts.equals(env, [], found, "%s's %s has no input with %r" % (target.label, action.mnemonic, words))
        for short_path in ctx.attr.inputs:
            found = [f for f in action.inputs.to_list() if f.short_path == short_path]
            asserts.true(env, len(found) > 0, "%s's %s takes %s as an input" % (target.label, action.mnemonic, short_path))
        asserts.equals(env, sorted(ctx.attr.estimate_inputs), estimate_inputs(action), "%s's %s reads exactly its extraction's files of estimates" % (target.label, action.mnemonic))
    return analysistest.end(env)

# Tests that each of `target_under_test`'s actions of `mnemonic` has every
# argument of `arguments`, an argument with each of `containing`, none that
# holds any of `absent`, every input of `inputs`, by its short path, no
# input, its program's runfiles among them, whose path holds any of
# `absent_inputs`, and of an extraction's files of estimates
# (`estimate_inputs` in ledare/spec_check_test.bzl), those of
# `estimate_inputs`, short paths, and no other, none where it names none.
pool_actions_test = analysistest.make(
    _pool_actions_test_impl,
    extra_target_under_test_aspects = [pool_actions],
    attrs = {
        "absent": attr.string_list(),
        "absent_inputs": attr.string_list(),
        "arguments": attr.string_list(),
        "containing": attr.string_list(),
        "containing_files": attr.label_list(allow_files = True),
        "estimate_inputs": attr.string_list(),
        "inputs": attr.string_list(),
        "mnemonic": attr.string(mandatory = True),
    },
)

# Each check that reads the pool, by its key in ledare.bzl's _POOL_CHECKS:
# the suffix of its program's binary beside the block's own, or of a
# check whose program is Rust's, that program, which its action gives the
# PDK's files (`binary` in _POOL_CHECKS), its report
# action's mnemonic, and the answers file that it reads that holds what the
# block takes, the pool's programs' but of the electromigration check,
# whose own holds it. The electromigration check's planner, a Rust program
# of its own, one for every block, plans the pool, which its rule names.
# Each report reads the answers that the block's own report reads
# (`pool_check_answers`), so that it builds as the block's does.
_CHECKS = {
    "diode_bias": ("//ledare/signoff/diode_bias:diode_bias_report", "LedareDiodeBiasReport", "pool"),
    "electromigration": ("//ledare/signoff/electromigration:electromigration_report", "LedareElectromigrationReport", "electromigration"),
    "high_voltage_wells": ("//ledare/signoff/high_voltage_wells:high_voltage_wells_report", "LedareHighVoltageWellsReport", "pool"),
    "hot_carriers": ("//ledare/signoff/hot_carriers:hot_carriers_report", "LedareHotCarriersReport", "pool"),
    "narrow_poly": ("//ledare/signoff/poly_currents:narrow_poly_report", "LedareNarrowPolyReport", "pool"),
    "poly_currents": ("//ledare/signoff/poly_currents:poly_currents_report", "LedarePolyCurrentsReport", "pool"),
    "preferred_resistor_currents": ("//ledare/signoff/resistor_currents:preferred_resistor_currents_report", "LedarePreferredResistorCurrentsReport", "pool"),
    "resistor_currents": ("//ledare/signoff/resistor_currents:resistor_currents_report", "LedareResistorCurrentsReport", "pool"),
    "voltages": ("//ledare/signoff/voltages:voltages_report", "LedareVoltagesReport", "pool"),
}

# What no report is given: the pools' plans, the block's code and its spec,
# which the readings action reads in its place; of the pools, only the
# results directories whose plots its readings name (`_RESULTS`).
_READ_ELSEWHERE = [
    "--simulation-manifest",
    "--channel-manifest",
    "--generator=",
    "--spec=",
    "--spec-file=",
    "--parameters-file=",
    "--requirements-file=",
    "--child=",
    "--declarations=",
]

# What no planning or readings action takes: the generator, as their
# programs build no block, nor the spec's class, as they read its hooks'
# file (`--spec-file`).
_NOT_GIVEN = [
    "--generator",
    "--spec",
]

# The results directories that each check's report is given, as its
# readings name their periods' plots, by its flags (`periods` and `channels`
# of ledare.bzl's _POOL_CHECKS): the electromigration check's pool's of the
# checks that read its activities' periods, the hot carrier check's own pool
# of channels', and none of the poly checks, which read the DC states alone.
_POOL_RESULTS = ["--simulation-results=", "--simulation-mismatch-results="]
_RESULTS = {
    "diode_bias": _POOL_RESULTS,
    "electromigration": _POOL_RESULTS,
    "high_voltage_wells": _POOL_RESULTS,
    "hot_carriers": ["--channel-results="],
    "narrow_poly": [],
    "poly_currents": [],
    "preferred_resistor_currents": _POOL_RESULTS,
    "resistor_currents": _POOL_RESULTS,
    "voltages": _POOL_RESULTS,
}
_ALL_RESULTS = _POOL_RESULTS + ["--channel-results="]

# The estimate of a figure that only the electromigration check holds,
# licon's, whose edit reruns no planning and no readings, as the pools'
# programs read the pool's programs' answers, filled from the column alone.
_CHECKS_OWN = ["estimated_licon_electromigration"]

def pool_estimates_tests(name, of, pdk, exceptions, absent):
    """A block of this package that takes estimates, and its pool's tests.

    `of`, a block of this package, taking what `exceptions` says of
    Ledare's estimates, and the analysis tests of its pool's actions. The
    block, `name`, is made by the rules that `ledare_block` makes a block's
    facts, its exceptions' extraction (`name_exceptions_extract`) and its
    `name` by, without its tests, as its electromigration test would refuse
    what it takes where nothing in it rests on it; under `of`'s label, so
    that `of`'s layout on `pdk` is its own. Its answers files of the pool's
    programs and of the electromigration check's report,
    `name_pool_answers` and `name_electromigration_answers`, its pool's
    planning, `name_pool`, the hot carrier check's pool of channels,
    `name_channels`, the pools' readings, `name_readings`, and each check's
    report, `name_<check>_report`, by the checks' programs, then test that
    each answers action reads its extraction's file of what the planning
    reads on `pdk`, which holds the names and values of what it takes
    (`taken_estimates_test`), and no other of the extraction's files, nor
    the exceptions file; that the planning, the readings and the reports
    read none of them, as they read the compiled answers; that each pool's
    planning is given exactly the block's own files,
    the PDK's descriptor, `of`'s circuit, parameters, spec's hooks and
    requirements, and the block's own answers of the pool's programs, never
    the PDK's, and no generator or spec's class; that the planning and the
    readings read no estimate of a figure that only the electromigration
    check holds; that the readings read the same files and the pool of
    channels; that each report reads its readings and is given no pool's
    plan nor the block's code, and of the pools the results directories
    whose plots its readings name alone (`_RESULTS`); and that no action has
    an argument with any
    of `absent`, its reasons: `name_<answers>_answers_test`,
    `name_pool_test`, `name_pool_files_test`, `name_channels_test`,
    `name_channels_files_test`, `name_readings_test` and
    `name_<check>_report_test`.

    Args:
      name: The block, and the prefix of its pool's targets and tests.
      of: A block of this package, by its name.
      pdk: The process of `of`'s layout.
      exceptions: The block's exceptions file, whose `target:` is `name`.
      absent: Words of its reasons, which no argument of any action has.
    """
    package = native.package_name()
    rules_for_tests.facts(
        name = name + "_facts",
        testonly = True,
        exceptions = "@@//%s:%s" % (package, exceptions),
        has_layout = True,
        has_spec = True,
        pdks = {pdk: PDKS[pdk]},
        processes = [pdk],
        target = name,
        tags = ["manual"],
    )
    rules_for_tests.exceptions_extract(
        name = name + "_exceptions_extract",
        testonly = True,
        exceptions = exceptions,
        facts = ":" + name + "_facts",
        tags = ["manual"],
    )
    rules_for_tests.block(
        name = name,
        testonly = True,
        block = "//%s:%s" % (package, of),
        exceptions = ":" + name + "_exceptions_extract",
        facts = ":" + name + "_facts",
        parameters_files = {pdk: ":%s_%s_parameters" % (of, pdk)},
        processes = [pdk],
        requirements_files = {pdk: ":%s_%s_requirements" % (of, pdk)},
        tags = ["manual"],
        deps = [":" + of],
    )
    taken = "%s/%s_exceptions_extract/%s/planned_estimates.binpb" % (package, name, pdk)

    # What no action reads: the exceptions file. Of the extraction's files,
    # each action's are given exactly (`estimate_inputs`), as the files of
    # its reasons, which the tests and tables read, reach none.
    unread = [exceptions]
    for answers in ("pool", "electromigration"):
        target = "%s_%s_answers" % (name, answers)
        rules_for_tests.block_answers(target, ":" + name, pdk, answers)
        pool_actions_test(
            name = target + "_test",
            absent = absent,
            absent_inputs = unread,
            containing = ["--taken-estimates=", "/" + taken],
            estimate_inputs = [taken],
            mnemonic = "LedareAnswers",
            target_under_test = ":" + target,
        )
    layout = ":%s_%s_layout" % (of, pdk)
    tools = ":%s_%s_" % (of, pdk)

    # What the pools' Rust programs are given in place of the block's code
    # and its PDK's files, each file once by its flag: the PDK's descriptor,
    # the layout's circuit, the block's parameters, its spec's hooks' bundle
    # and its use's requirements, all of `of`'s; and the block's own answers
    # of the pool's programs, which hold what it takes, never the PDK's.
    descriptor_target = PDK_TARGETS[pdk].descriptor_binpb
    given = {
        "--circuit": "%s/%s_%s_circuit.binpb" % (package, of, pdk),
        "--parameters-file": "%s/%s_%s_parameters.binpb" % (package, of, pdk),
        "--requirements-file": "%s/%s_%s_requirements.binpb" % (package, of, pdk),
        "--spec-file": "%s/%s_verification_hooks_spec.binpb" % (package, of),
    }
    given_targets = {"--descriptor": descriptor_target}
    own_answers = "%s/%s_pool_answers.binpb" % (package, name)
    pool = name + "_pool"
    electromigration_pool(
        name = pool,
        testonly = True,
        answers = ":%s_pool_answers" % name,
        block = ":" + name,
        layout = layout,
        tags = ["manual"],
    )
    pool_actions_test(
        name = pool + "_test",
        absent = absent,
        absent_inputs = _CHECKS_OWN + unread,
        mnemonic = "LedarePlan",
        target_under_test = ":" + pool,
    )
    spec_simulations_test(
        name = pool + "_files_test",
        absent = _NOT_GIVEN,
        arguments = ["--pdk=" + pdk, "--block=//%s:%s" % (package, of)],
        file_targets = given_targets,
        files = dict(given, **{"--answers": own_answers}),
        stages = 2,
        target_under_test = ":" + pool,
    )
    channels = name + "_channels"
    channel_pool(
        name = channels,
        testonly = True,
        answers = ":%s_pool_answers" % name,
        block = ":" + name,
        layout = layout,
        tags = ["manual"],
    )
    pool_actions_test(
        name = channels + "_test",
        absent = absent,
        absent_inputs = _CHECKS_OWN + unread,
        mnemonic = "LedarePlan",
        target_under_test = ":" + channels,
    )
    spec_simulations_test(
        name = channels + "_files_test",
        absent = _NOT_GIVEN,
        arguments = ["--pdk=" + pdk, "--block=//%s:%s" % (package, of)],
        file_targets = given_targets,
        files = dict(given, **{"--pool-answers": own_answers}),
        stages = 1,
        target_under_test = ":" + channels,
    )
    readings = name + "_readings"
    rules_for_tests.pool_readings(
        name = readings,
        testonly = True,
        block = ":" + name,
        channels = ":" + channels,
        layout = layout,
        pool_answers = ":%s_pool_answers" % name,
        prefix = name,
        simulations = ":" + pool,
        tags = ["manual"],
    )
    pool_actions_test(
        name = readings + "_test",
        absent = absent + [flag + "=" for flag in _NOT_GIVEN],
        absent_inputs = _CHECKS_OWN + unread,
        # Each of the pools' files by its path, which no other flag's names.
        containing = [
            "--channel-manifest=",
            "--readings=hot_carriers=",
        ] + ["/" + path for path in given.values() + [own_answers]],
        containing_files = [descriptor_target],
        mnemonic = "LedarePoolReadings",
        target_under_test = ":" + readings,
    )
    for check, (tool, mnemonic, answers) in _CHECKS.items():
        report = "%s_%s_report" % (name, check)
        chosen = rules_for_tests.pool_check_answers(name, check)
        rust = tool.startswith("//")
        rules_for_tests.pool_report(
            name = report,
            testonly = True,
            answers = chosen.answers,
            block = ":" + name,
            check = check,
            layout = layout,
            pool_answers = chosen.pool_answers,
            readings = ":" + readings,
            runner = tool if rust else tools + tool,
            tags = ["manual"],
        )
        pool_actions_test(
            name = report + "_test",
            absent = absent + _READ_ELSEWHERE + [flag for flag in _ALL_RESULTS if flag not in _RESULTS[check]],
            absent_inputs = unread,
            containing = [
                "%s_%s_answers.binpb" % (name, answers),
                "%s_%s_readings.binpb" % (name, check),
            ] + _RESULTS[check],
            mnemonic = mnemonic,
            target_under_test = ":" + report,
        )
