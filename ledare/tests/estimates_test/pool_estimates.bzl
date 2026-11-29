# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What reaches a block's pool's actions of what it takes of Ledare's
estimates that the pool's planning reads: the actions of its answers
files, of the pool's programs and of the electromigration check's report,
which take it, and its planning's and each of the checks' report actions,
which read those files, as analysis tests read their arguments."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ledare:ledare.bzl", "rules_for_tests")
load("//ledare:users.bzl", "USERS")
load("//ledare/spec:simulation.bzl", "channel_simulations", "electromigration_simulations")

visibility(USERS)

def _pool_actions_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    actions = [action for action in analysistest.target_actions(env) if action.mnemonic == ctx.attr.mnemonic]
    asserts.true(env, len(actions) > 0, "%s has a %s action" % (target.label, ctx.attr.mnemonic))
    for action in actions:
        for argument in ctx.attr.arguments:
            asserts.true(env, argument in action.argv, "%s's %s takes %s" % (target.label, action.mnemonic, argument))
        for words in ctx.attr.containing:
            found = [argument for argument in action.argv if words in argument]
            asserts.true(env, len(found) > 0, "%s's %s has an argument with %r" % (target.label, action.mnemonic, words))
        for words in ctx.attr.absent:
            found = [argument for argument in action.argv if words in argument]
            asserts.equals(env, [], found, "%s's %s has no argument with %r" % (target.label, action.mnemonic, words))
        for words in ctx.attr.absent_inputs:
            found = [f.short_path for f in action.inputs.to_list() if words in f.short_path]
            asserts.equals(env, [], found, "%s's %s has no input with %r" % (target.label, action.mnemonic, words))
    return analysistest.end(env)

# Tests that each of `target_under_test`'s actions of `mnemonic` has every
# argument of `arguments`, an argument with each of `containing`, none that
# holds any of `absent`, and no input, its program's runfiles among them,
# whose path holds any of `absent_inputs`.
pool_actions_test = analysistest.make(
    _pool_actions_test_impl,
    attrs = {
        "absent": attr.string_list(),
        "absent_inputs": attr.string_list(),
        "arguments": attr.string_list(),
        "containing": attr.string_list(),
        "mnemonic": attr.string(mandatory = True),
    },
)

# Each check that reads the pool, by its key in ledare.bzl's _POOL_CHECKS:
# the suffix of its program's binary beside the block's own, or of a
# check whose program is Rust's, that program, which its action gives the
# PDK's files (`binary` in _POOL_CHECKS), its report
# action's mnemonic, and the answers file that it reads that holds what the
# block takes, the pool's programs' but of the electromigration check,
# whose own holds it. The electromigration check's planner, a program of
# its own, `electromigration_plan_tool`, plans the pool. Each report reads the answers that the block's own report reads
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

# The checks whose Rust programs read the PDK's sign-off file, which their
# actions give them (`signoff` of ledare.bzl's _POOL_CHECKS).
_SIGNOFF = ["diode_bias", "high_voltage_wells", "preferred_resistor_currents", "resistor_currents"]

# What no report is given: the pools, the block's code and its spec, which
# the readings action reads in its place.
_READ_ELSEWHERE = [
    "--simulation-",
    "--channel-",
    "--generator=",
    "--spec=",
    "--parameters-file=",
    "--requirements-file=",
    "--child=",
]

def pool_estimates_tests(name, of, pdk, arguments, absent, declined_estimates = {}, estimate_overrides = {}):
    """A block of this package that takes estimates, and its pool's tests.

    `of`, a block of this package, taking `declined_estimates` and
    `estimate_overrides`, and the analysis tests of its pool's actions. The
    block, `name`, is made by the rule that `ledare_block` makes a
    block's `name` by, without its tests, as its electromigration test would
    refuse what it takes where nothing in it rests on it; under `of`'s
    label, so that `of`'s layout on `pdk` is its own. Its answers files of
    the pool's programs and of the electromigration check's report,
    `name_pool_answers` and `name_electromigration_answers`, its pool's
    planning, `name_pool`, the hot carrier check's pool of channels,
    `name_channels`, the pools' readings, `name_readings`, and each check's
    report, `name_<check>_report`, by `of`'s programs, then test that each
    answers action has `arguments`, the names and values of what it takes,
    that the planning, the readings and the reports read the block's own
    file, that the readings read the pool of channels, that each report
    reads its readings and is given neither a pool nor the block's code,
    and that no action has an argument with any of
    `absent`, its reasons: `name_<answers>_answers_test`, `name_pool_test`,
    `name_readings_test` and `name_<check>_report_test`.

    Args:
      name: The block, and the prefix of its pool's targets and tests.
      of: A block of this package, by its name.
      pdk: The process of `of`'s layout.
      arguments: The arguments that every answers action has.
      absent: Words that no argument of any action has.
      declined_estimates: The block's `declined_estimates`.
      estimate_overrides: The block's `estimate_overrides`, a dict from a
        process to a dict from an estimate to its value and why.
    """
    rules_for_tests.block(
        name = name,
        testonly = True,
        block = "//%s:%s" % (native.package_name(), of),
        declined_estimates = declined_estimates,
        estimate_overrides = {process: json.encode(overrides) for process, overrides in estimate_overrides.items()},
        parameters_files = {pdk: ":%s_%s_parameters" % (of, pdk)},
        processes = [pdk],
        requirements_files = {pdk: ":%s_%s_requirements" % (of, pdk)},
        tags = ["manual"],
        deps = [":" + of],
    )
    for answers in ("pool", "electromigration"):
        target = "%s_%s_answers" % (name, answers)
        rules_for_tests.block_answers(target, ":" + name, pdk, answers)
        pool_actions_test(
            name = target + "_test",
            absent = absent,
            arguments = arguments,
            mnemonic = "LedareAnswers",
            target_under_test = ":" + target,
        )
    layout = ":%s_%s_layout" % (of, pdk)
    tools = ":%s_%s_" % (of, pdk)
    pool = name + "_pool"
    electromigration_simulations(
        name = pool,
        testonly = True,
        answers = ":%s_pool_answers" % name,
        block = ":" + name,
        layout = layout,
        runner = tools + "electromigration_plan_tool",
        models = "//ledare/pdk:%s_models" % pdk,
        mismatch_models = "//ledare/pdk:%s_mismatch_models" % pdk,
        tags = ["manual"],
    )
    pool_actions_test(
        name = pool + "_test",
        absent = absent,
        # The planning reads the pool's programs' answers, filled from the
        # column alone, and no estimate of a figure that only the
        # electromigration check holds, as licon's, whose edit then reruns
        # no planning.
        absent_inputs = ["estimated_licon_electromigration"],
        containing = ["%s_pool_answers.binpb" % name],
        mnemonic = "LedarePlan",
        target_under_test = ":" + pool,
    )
    channels = name + "_channels"
    channel_simulations(
        name = channels,
        testonly = True,
        answers = ":%s_pool_answers" % name,
        block = ":" + name,
        layout = layout,
        runner = tools + "hot_carriers_plan_tool",
        models = "//ledare/pdk:%s_models" % pdk,
        mismatch_models = "//ledare/pdk:%s_mismatch_models" % pdk,
        tags = ["manual"],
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
        runner = tools + "electromigration_readings_tool",
        simulations = ":" + pool,
        tags = ["manual"],
    )
    pool_actions_test(
        name = readings + "_test",
        absent = absent,
        containing = [
            "%s_pool_answers.binpb" % name,
            "--channel-manifest=",
            "--readings=hot_carriers=",
        ],
        mnemonic = "LedarePoolReadings",
        target_under_test = ":" + readings,
    )
    for check, (tool, mnemonic, answers) in _CHECKS.items():
        report = "%s_%s_report" % (name, check)
        chosen = rules_for_tests.pool_check_answers(name, pdk, check)
        rust = tool.startswith("//")
        rules_for_tests.pool_report(
            name = report,
            testonly = True,
            answers = chosen.answers,
            block = ":" + name,
            check = check,
            descriptor = "//ledare/pdk:%s_descriptor_binpb" % pdk if rust else None,
            signoff = "//ledare/pdk:%s_signoff_binpb" % pdk if rust and check in _SIGNOFF else None,
            layout = layout,
            pool_answers = chosen.pool_answers,
            readings = ":" + readings,
            runner = tool if rust else tools + tool,
            tags = ["manual"],
        )
        pool_actions_test(
            name = report + "_test",
            absent = absent + _READ_ELSEWHERE,
            containing = [
                "%s_%s_answers.binpb" % (name, answers),
                "%s_%s_readings.binpb" % (name, check),
            ],
            mnemonic = mnemonic,
            target_under_test = ":" + report,
        )
