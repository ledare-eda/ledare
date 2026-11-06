"""What reaches a block's pool's actions of what it takes of Ledare's
estimates that the pool's planning reads: its planning's and each of the
checks' report actions' arguments, which analysis tests read."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ic/ledare:ledare.bzl", "rules_for_tests")
load("//ic/ledare:users.bzl", "USERS")
load("//ic/ledare/spec:simulation.bzl", "electromigration_simulations")

visibility(USERS)

def _pool_actions_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    actions = [action for action in analysistest.target_actions(env) if action.mnemonic == ctx.attr.mnemonic]
    asserts.true(env, len(actions) > 0, "%s has a %s action" % (target.label, ctx.attr.mnemonic))
    for action in actions:
        for argument in ctx.attr.arguments:
            asserts.true(env, argument in action.argv, "%s's %s takes %s" % (target.label, action.mnemonic, argument))
        for words in ctx.attr.absent:
            found = [argument for argument in action.argv if words in argument]
            asserts.equals(env, [], found, "%s's %s has no argument with %r" % (target.label, action.mnemonic, words))
    return analysistest.end(env)

# Tests that each of `target_under_test`'s actions of `mnemonic` has every
# argument of `arguments` and none that holds any of `absent`.
pool_actions_test = analysistest.make(
    _pool_actions_test_impl,
    attrs = {
        "absent": attr.string_list(),
        "arguments": attr.string_list(mandatory = True),
        "mnemonic": attr.string(mandatory = True),
    },
)

# Each check that reads the pool, by its key in ledare.bzl's _POOL_CHECKS:
# the suffix of its program's binary beside the block's own, and its
# report action's mnemonic. The electromigration check's program plans
# the pool too.
_CHECKS = {
    "diode_bias": ("diode_bias_tool", "LedareDiodeBiasReport"),
    "electromigration": ("electromigration_plan_tool", "LedareElectromigrationReport"),
    "high_voltage_wells": ("high_voltage_wells_tool", "LedareHighVoltageWellsReport"),
    "hot_carriers": ("hot_carriers_tool", "LedareHotCarriersReport"),
    "narrow_poly": ("narrow_poly_tool", "LedareNarrowPolyReport"),
    "poly_currents": ("poly_currents_tool", "LedarePolyCurrentsReport"),
    "preferred_resistor_currents": ("preferred_resistor_currents_tool", "LedarePreferredResistorCurrentsReport"),
    "resistor_currents": ("resistor_currents_tool", "LedareResistorCurrentsReport"),
    "voltages": ("voltages_tool", "LedareVoltagesReport"),
}

def pool_estimates_tests(name, of, pdk, arguments, absent, declined_estimates = {}, estimate_overrides = {}):
    """A block of this package that takes estimates, and its pool's tests.

    `of`, a block of this package, taking `declined_estimates` and
    `estimate_overrides`, and the analysis tests of its pool's actions. The
    block, `name`, is made by the rule that `ledare_block` makes a
    block's `name` by, without its tests, as its electromigration test would
    refuse what it takes where nothing in it rests on it; under `of`'s
    label, so that `of`'s layout on `pdk` is its own. Its pool's planning,
    `name_pool`, and each check's report, `name_<check>_report`, by `of`'s
    programs, then test that each of their actions has `arguments`, the
    names and values of what it takes, and no argument with any of
    `absent`, its reasons, `name_pool_test` and `name_<check>_report_test`.

    Args:
      name: The block, and the prefix of its pool's targets and tests.
      of: A block of this package, by its name.
      pdk: The process of `of`'s layout.
      arguments: The arguments that every action has.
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
    layout = ":%s_%s_layout" % (of, pdk)
    tools = ":%s_%s_" % (of, pdk)
    pool = name + "_pool"
    electromigration_simulations(
        name = pool,
        testonly = True,
        block = ":" + name,
        layout = layout,
        runner = tools + _CHECKS["electromigration"][0],
        models = "//ic/ledare/pdk:%s_models" % pdk,
        mismatch_models = "//ic/ledare/pdk:%s_mismatch_models" % pdk,
        tags = ["manual"],
    )
    pool_actions_test(
        name = pool + "_test",
        absent = absent,
        arguments = arguments,
        mnemonic = "LedarePlan",
        target_under_test = ":" + pool,
    )
    for check, (tool, mnemonic) in _CHECKS.items():
        report = "%s_%s_report" % (name, check)
        rules_for_tests.pool_report(
            name = report,
            testonly = True,
            block = ":" + name,
            check = check,
            layout = layout,
            runner = tools + tool,
            simulations = ":" + pool,
            tags = ["manual"],
        )
        pool_actions_test(
            name = report + "_test",
            absent = absent,
            arguments = arguments,
            mnemonic = mnemonic,
            target_under_test = ":" + report,
        )
