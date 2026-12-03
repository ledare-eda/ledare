# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Unit tests of listing.bzl: what loading a BUILD file fails on for
`unsimulated`, and the lines that the tables read; and Ledare's estimates as
the exceptions' extraction gets them, with their readers."""

load("@bazel_skylib//lib:unittest.bzl", "asserts", "unittest")
load(":internal.bzl", "INTERNAL")
load(":listing.bzl", "ESTIMATES", "ESTIMATE_KINDS", "ESTIMATE_READERS", "ESTIMATE_REASON_READERS", "estimate_extraction_arguments", "estimate_spec_extraction_arguments", "unsimulated_arguments", "unsimulated_problems")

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

# Estimates of the tests' own: a mismatch of gf180mcuD's, a finger's stress
# of gf180mcuD's, and of sky130A's check figures one of several figures, a
# column that the pool's planning reads, and a rule, which states none.
_ESTIMATES = {
    "estimated_column": struct(pdks = ["sky130A"], fills = "signoff", answers = "electromigration", figures = [], unit = "times", plans = True),
    "estimated_mismatch": struct(pdks = ["gf180mcuD"], fills = "mismatch", answers = "", figures = [], unit = "% um"),
    "estimated_rule": struct(pdks = ["sky130A"], fills = "signoff", answers = "voltages", figures = ["core: nmos", "core: pmos"], unit = "V"),
    "estimated_stress": struct(pdks = ["gf180mcuD"], fills = "stress", answers = "", figures = [], unit = "times the coefficients"),
    "estimated_well": struct(pdks = ["sky130A"], fills = "signoff", answers = "well_bias", figures = [], unit = ""),
}

def _estimates_impl(ctx):
    """Ledare's estimates as the extraction gets them, and their readers.

    Each estimate with its PDKs, what it fills, its figures, its unit and
    whether the pool's planning reads it, which the extraction validates a
    target's declines and overrides by (ledare/exceptions/, whose tests
    hold what it refuses), and each reader of the reasons by the names of
    the estimates that it reads: the spec's, those of a model's data; a
    check's, those of the fields of the catalogue that its program reads;
    and the table's, every estimate.
    """
    env = unittest.begin(ctx)
    asserts.equals(env, [
        "--estimate=estimated_column|sky130A|signoff||times|1",
        "--estimate=estimated_mismatch|gf180mcuD|mismatch||% um|0",
        "--estimate=estimated_rule|sky130A|signoff|core: nmos,core: pmos|V|0",
        "--estimate=estimated_stress|gf180mcuD|stress||times the coefficients|0",
        "--estimate=estimated_well|sky130A|signoff|||0",
        "--estimate-reader=spec|estimated_mismatch,estimated_stress",
        "--estimate-reader=voltages|",
    ], estimate_extraction_arguments(
        estimates = _ESTIMATES,
        readers = {"spec": ["estimated_mismatch", "estimated_stress"], "voltages": []},
    ))
    asserts.equals(env, [
        "--estimate-spec=estimated_column|signoff||times|1",
        "--estimate-spec=estimated_mismatch|mismatch||% um|0",
        "--estimate-spec=estimated_rule|signoff|core: nmos,core: pmos|V|0",
        "--estimate-spec=estimated_stress|stress||times the coefficients|0",
        "--estimate-spec=estimated_well|signoff|||0",
        "--estimate-reader=spec|estimated_mismatch,estimated_stress",
        "--estimate-reader=voltages|",
    ], estimate_spec_extraction_arguments(
        estimates = _ESTIMATES,
        readers = {"spec": ["estimated_mismatch", "estimated_stress"], "voltages": []},
    ))

    # Ledare's own: the spec's readers read a model's data alone, a check's
    # test the figures that its program reads, and the table every one.
    spec = ESTIMATE_REASON_READERS["spec"]
    asserts.true(env, "estimated_resistor_mismatch" in spec)
    asserts.true(env, "estimated_diffusion_stress" in spec)
    asserts.false(env, "estimated_gate_body_voltage" in spec)
    asserts.equals(env, ["estimated_forward_bias", "estimated_gate_body_voltage", "estimated_poly_resistor_voltage"], ESTIMATE_REASON_READERS["voltages"])
    asserts.equals(env, ESTIMATE_REASON_READERS["voltages"], ESTIMATE_REASON_READERS["diode_bias"])
    asserts.equals(env, ["estimated_electromigration_at_125c", "estimated_licon_electromigration"], ESTIMATE_REASON_READERS["electromigration"])
    asserts.equals(env, sorted(ESTIMATES), ESTIMATE_REASON_READERS["table"])
    asserts.equals(env, sorted(["spec", "table"] + list(ESTIMATE_READERS)), sorted(ESTIMATE_REASON_READERS))
    asserts.equals(env, ["mismatch", "planned", "stress"], ESTIMATE_KINDS)

    # The column above 90 °C alone is read by the pool's planning, not
    # licon's figure, which only the check holds.
    asserts.true(env, ESTIMATES["estimated_electromigration_at_125c"].plans)
    asserts.false(env, ESTIMATES["estimated_licon_electromigration"].plans)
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
