# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Unit tests of simulation.bzl's `round_sessions`: what the solver's
template checks of a round's requests and markers, across every set, before
it declares any solve."""

load("@bazel_skylib//lib:unittest.bzl", "asserts", "unittest")
load("//ledare:internal.bzl", "INTERNAL")
load(":simulation.bzl", "round_sessions")

visibility(INTERNAL)

_ROUND = "//p:pool, stage 0"
_A = "a" * 64
_B = "b" * 64

def _problem(env, checked, *parts):
    """Asserts that `checked` holds a problem with each of `parts`.

    It holds no sessions or plots.
    """
    asserts.true(env, checked.problem != None, "%r is refused" % (checked,))
    for part in parts:
        asserts.true(env, part in (checked.problem or ""), "%r says %r" % (checked.problem, part))
    asserts.equals(env, [], checked.sessions)
    asserts.equals(env, {}, checked.plots)

def _round_sessions_impl(ctx):
    """A round's sessions by set, its plots by session, and each refusal.

    A defect is refused whichever set holds it.
    """
    env = unittest.begin(ctx)
    checked = round_sessions(
        _ROUND,
        [("ordinary", [_A + ".binpb"]), ("mismatch", [_B + ".binpb"])],
        [_B + "/1.arrow", _A + "/0.arrow", _A + "/capture.arrow"],
    )
    asserts.equals(env, None, checked.problem)
    asserts.equals(env, [("ordinary", [(0, _A)]), ("mismatch", [(0, _B)])], checked.sessions)
    asserts.equals(env, {_A: ["0.arrow", "capture.arrow"], _B: ["1.arrow"]}, checked.plots)

    # A malformed request of the second set refuses the round, the first
    # set's sessions too: the template declares no solve of either.
    _problem(
        env,
        round_sessions(_ROUND, [("ordinary", [_A + ".binpb"]), ("mismatch", ["typo.binpb"])], []),
        "the request typo.binpb isn't named <64 lower-case hexadecimal digits>.binpb",
    )
    _problem(
        env,
        round_sessions(_ROUND, [("ordinary", [_A.upper() + ".binpb"])], []),
        "isn't named <64 lower-case hexadecimal digits>.binpb",
    )

    # A marker of a session that no set's requests hold, which a template of
    # one set alone, consulting markers by its requests, would pass.
    _problem(
        env,
        round_sessions(_ROUND, [("ordinary", [_A + ".binpb"]), ("mismatch", [])], ["typo/0.arrow"]),
        "the plot's marker typo/0.arrow names a session that no set's requests hold",
    )
    _problem(
        env,
        round_sessions(_ROUND, [("ordinary", [_A + ".binpb"])], [_A + "/x/0.arrow"]),
        "isn't <session>/<name>.arrow",
    )
    _problem(
        env,
        round_sessions(_ROUND, [("ordinary", [_A + ".binpb"])], [_A + "/.arrow"]),
        "isn't <session>/<name>.arrow",
    )
    _problem(
        env,
        round_sessions(_ROUND, [("ordinary", [_A + ".binpb"])], [_A + "/P.arrow", _A + "/p.arrow"]),
        "differ only in case",
    )
    asserts.equals(env, None, round_sessions(_ROUND, [("ordinary", []), ("mismatch", [])], []).problem)
    return unittest.end(env)

_round_sessions_test = unittest.make(_round_sessions_impl)

def simulation_bzl_test_suite(name):
    """The tests of simulation.bzl, `<name>_<case>` each, and `name`, a suite.

    Args:
      name: The suite's name, which each test's starts with.
    """
    tests = {
        "round_sessions": _round_sessions_test,
    }
    for case, test in tests.items():
        test(name = "%s_%s" % (name, case))
    native.test_suite(
        name = name,
        tests = [":%s_%s" % (name, case) for case in tests],
    )
