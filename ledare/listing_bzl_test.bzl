# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Unit tests of listing.bzl: what loading a BUILD file fails on for
`unsimulated`, the lines that the tables read, and `ESTIMATE_KINDS`."""

load("@bazel_skylib//lib:unittest.bzl", "asserts", "unittest")
load("//ledare/pdk:answers.bzl", "ANSWERS")
load(":internal.bzl", "INTERNAL")
load(":listing.bzl", "ESTIMATE_KINDS", "unsimulated_arguments", "unsimulated_problems")
load(":pdk_checks.bzl", "ESTIMATE_ANSWER_FIELDS")

visibility(INTERNAL)

_WHY = "a test of the listing"

def _one(env, problems, *parts):
    """Asserts that `problems` is one, holding each of `parts`."""
    asserts.equals(env, 1, len(problems), "%r is one problem" % (problems,))
    for part in parts:
        asserts.true(env, part in problems[0], "%r says %r" % (problems, part))

def _unsimulated_impl(ctx):
    """What a target's spec checks leave out, and the tables' lines of it.

    A dict of the kinds that the runner knows, each with why, only of a
    target with a spec; the lines by kind.
    """
    env = unittest.begin(ctx)
    asserts.equals(env, [], unsimulated_problems("t", {}))
    asserts.equals(env, [], unsimulated_problems("t", {"gradients": _WHY, "monte_carlo": _WHY}))
    _one(env, unsimulated_problems("t", {"statistics": _WHY}), "unsimulated: t's statistics is no simulation that a spec check leaves out; those are gradients, monte_carlo")
    _one(env, unsimulated_problems("t", {"monte_carlo": " "}), "unsimulated: t's monte_carlo has a why that is blank")
    _one(env, unsimulated_problems("t", {"gradients": "a\nb"}), "has a why that has a line feed")
    _one(env, unsimulated_problems("t", {"gradients": _WHY}, spec = False), "unsimulated: t has no spec, whose checks would leave out gradients")
    asserts.equals(env, [], unsimulated_problems("t", {}, spec = False))
    asserts.equals(env, [
        "--unsimulated=gradients|why, with | in it",
        "--unsimulated=monte_carlo|another",
    ], unsimulated_arguments({"gradients": "why, with | in it", "monte_carlo": "another"}))
    asserts.equals(env, [], unsimulated_arguments({}))
    return unittest.end(env)

_unsimulated_test = unittest.make(_unsimulated_impl)

def _estimates_impl(ctx):
    """Tests estimate kinds and that `ESTIMATE_ANSWER_FIELDS` covers `ANSWERS`."""
    env = unittest.begin(ctx)
    asserts.equals(env, ["mismatch", "planned", "stress"], ESTIMATE_KINDS)
    asserts.equals(
        env,
        sorted({field: True for field in ESTIMATE_ANSWER_FIELDS}.keys()),
        list(ESTIMATE_ANSWER_FIELDS),
    )
    for traits in ANSWERS.values():
        for field in traits.answers_fields:
            asserts.true(
                env,
                field in ESTIMATE_ANSWER_FIELDS,
                "%r from ANSWERS must be in ESTIMATE_ANSWER_FIELDS" % field,
            )
    return unittest.end(env)

_estimates_test = unittest.make(_estimates_impl)

def listing_bzl_test_suite(name):
    """The tests of listing.bzl, `<name>_<case>` each, and `name`, a suite.

    Each target is named for its case, so that a failure says which.

    Args:
      name: The suite's name, which each test's starts with.
    """
    tests = {
        "estimates": _estimates_test,
        "unsimulated": _unsimulated_test,
    }
    for case, test in tests.items():
        test(name = "%s_%s" % (name, case))
    native.test_suite(
        name = name,
        tests = [":%s_%s" % (name, case) for case in tests],
    )
