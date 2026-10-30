"""Unit tests of voltages.bzl: the reason that `excursions` gives each item,
by its PDK, its cause and its stimulus."""

load("@bazel_skylib//lib:unittest.bzl", "asserts", "unittest")
load(":voltages.bzl", "excursions")

def _reasons_impl(ctx):
    env = unittest.begin(ctx)
    found = excursions({
        "gf180mcuD": {"M1: V_GS": 1.08, "X1:MP: V_DS": 1.04},
        "sky130A": {
            "MN: V_GS": 1.09,
            "MN: reverse V_DB": 1.06,
            "MP: forward V_DB": 1.07,
            "X1:MP: forward V_SB": 1.15,
        },
    }, "ideal clocks")
    asserts.equals(env, ["gf180mcuD", "sky130A"], sorted(found))
    asserts.equals(env, 1.08, found["gf180mcuD"]["M1: V_GS"]["at_most"])
    asserts.equals(env, 1.07, found["sky130A"]["MP: forward V_DB"]["at_most"])

    # A forward bias by its quantity, a placed block's device too; any other
    # quantity, a reverse bias among them, past the rail.
    for item in ("MP: forward V_DB", "X1:MP: forward V_SB"):
        forward = found["sky130A"][item]["why"]
        asserts.true(env, "forward-biasing" in forward, forward)
        asserts.true(env, "decisions 3 and 7;" in forward, forward)
        asserts.true(env, "rather than answered unchecked" in forward, forward)
    for item in ("MN: reverse V_DB", "MN: V_GS"):
        why = found["sky130A"][item]["why"]
        asserts.true(env, "kicked past the rail" in why, why)
        asserts.true(env, "decisions 3, 7 and 11;" in why, why)
    for item in ("M1: V_GS", "X1:MP: V_DS"):
        why = found["gf180mcuD"][item]["why"]
        asserts.true(env, "past 3.63 V" in why, why)

    # Each with the stimulus that it depends on, and nothing that a test's
    # line of arguments can't hold.
    for pdk in found:
        for entry in found[pdk].values():
            asserts.true(env, "a gate's edge adds items" in entry["why"], entry["why"])
            asserts.false(env, "|" in entry["why"] or "\n" in entry["why"], entry["why"])
    gates = excursions({"sky130A": {"MP: forward V_DB": 1.07}}, "gates")
    why = gates["sky130A"]["MP: forward V_DB"]["why"]
    asserts.true(env, "copies of the gate that it drives" in why, why)
    return unittest.end(env)

_reasons_test = unittest.make(_reasons_impl)

def voltages_bzl_test_suite(name):
    """The tests of voltages.bzl, `<name>_<case>` each, and `name`, a suite.

    Args:
      name: The suite's name, which each test's starts with.
    """
    tests = {"reasons": _reasons_test}
    for case, test in tests.items():
        test(name = "%s_%s" % (name, case))
    native.test_suite(
        name = name,
        tests = [":%s_%s" % (name, case) for case in tests],
    )
