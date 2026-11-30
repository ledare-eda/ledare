# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What reaches the symmetry check's pool's and readings' actions of what a
block takes of Ledare's estimates of a mismatch: the names that it declines
and the figures that it gives in their place, on a process that has the
estimate, and neither on one that hasn't, as analysis tests read their
arguments."""

load("//ledare:ledare.bzl", "rules_for_tests")
load("//ledare/spec:simulation.bzl", "symmetry_simulations")
load("//ledare/tests/estimates_test:pool_estimates.bzl", "pool_actions_test")

visibility("private")

def symmetry_estimates_tests(name, of, library, forwarded, absent, declined_estimates = {}, estimate_overrides = {}):
    """A block of this package that takes estimates, and its symmetry tests.

    `of`, a block of this package with a layout on each process of
    `forwarded`, taking `declined_estimates` and `estimate_overrides`. The
    block, `name`, is made by the rule that `ledare_block` makes a block's
    `name` by, without its tests, as its spec test would refuse what it
    takes where nothing in it rests on it; under `of`'s label, so that
    `of`'s layouts are its own. On each process, its symmetry check's pool,
    `name_<pdk>_symmetry_simulations`, and readings,
    `name_<pdk>_symmetry_readings`, of `of`'s layout and its extraction,
    given the PDK's files as a block's are (its descriptor,
    `rules_for_tests.stress_coefficient_files` and
    `rules_for_tests.mismatch_estimate_files`), and the tests that every planning action of the pool and the readings'
    action have the arguments that `forwarded` gives for the process, and
    none with any of the words that `absent` gives for it:
    `name_<pdk>_symmetry_simulations_test` and
    `name_<pdk>_symmetry_readings_test`.

    Args:
      name: The block, and the prefix of its targets and tests.
      of: A block of this package, by its name.
      library: The target of `of`'s LedareBlockInfo: `of`, or
        `<of>_library` for an unfinished block or one without a spec.
      forwarded: Dict from each process to the arguments of what the block
        takes that its actions there have.
      absent: Dict from each process to words that no argument of its
        actions there has.
      declined_estimates: The block's `declined_estimates`.
      estimate_overrides: The block's `estimate_overrides`, a dict from a
        process to a dict from an estimate to its value and why.
    """
    pdks = sorted(forwarded)
    rules_for_tests.block(
        name = name,
        testonly = True,
        block = "//%s:%s" % (native.package_name(), of),
        declined_estimates = declined_estimates,
        estimate_overrides = {process: json.encode(overrides) for process, overrides in estimate_overrides.items()},
        parameters_files = {pdk: ":%s_%s_parameters" % (of, pdk) for pdk in pdks},
        processes = pdks,
        requirements_files = {pdk: ":%s_%s_requirements" % (of, pdk) for pdk in pdks},
        tags = ["manual"],
        deps = [":" + library],
    )
    for pdk in pdks:
        drawn = dict(
            extraction = ":%s_%s_extraction" % (of, pdk),
            layout = ":%s_%s_layout" % (of, pdk),
            descriptor = "//ledare/pdk:%s_descriptor_binpb" % pdk,
            estimates = rules_for_tests.mismatch_estimate_files(pdk),
            stress = rules_for_tests.stress_coefficient_files(pdk),
        )
        pool = "%s_%s_symmetry_simulations" % (name, pdk)
        symmetry_simulations(
            name = pool,
            testonly = True,
            block = ":" + name,
            models = "//ledare/pdk:%s_models" % pdk,
            mismatch_models = "//ledare/pdk:%s_mismatch_models" % pdk,
            tags = ["manual"],
            **drawn
        )
        readings = "%s_%s_symmetry_readings" % (name, pdk)
        rules_for_tests.symmetry_readings(
            name = readings,
            testonly = True,
            block = ":" + name,
            simulations = ":" + pool,
            tags = ["manual"],
            **drawn
        )
        for target, mnemonic in ((pool, "LedarePlan"), (readings, "LedareSymmetryReadings")):
            pool_actions_test(
                name = target + "_test",
                absent = absent[pdk],
                arguments = forwarded[pdk],
                mnemonic = mnemonic,
                target_under_test = ":" + target,
            )
