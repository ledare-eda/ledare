"""Unit tests of voltages.bzl: the entries that `excursions` makes of each
node, one for each cause that it bounds, each with its PDK's reason for
the cause and its stimulus."""

load("@bazel_skylib//lib:unittest.bzl", "asserts", "unittest")
load(":voltages.bzl", "excursions")

def _reasons_impl(ctx):
    env = unittest.begin(ctx)
    found = excursions({
        "gf180mcuD": {
            "X1:mid": {"overshoot": 1.04},
            "fn": {"PMOS forward bias": 2.44, "overshoot": 1.08},
        },
        "sky130A": {
            "outp": {"PMOS forward bias": 3.38, "overshoot": 1.16},
            "tail": {"overshoot": 1.09},
        },
    }, "ideal clocks")
    asserts.equals(env, ["gf180mcuD", "sky130A"], sorted(found))
    asserts.equals(env, ["X1:mid: overshoot", "fn: PMOS forward bias", "fn: overshoot"], sorted(found["gf180mcuD"]))
    asserts.equals(env, ["outp: PMOS forward bias", "outp: overshoot", "tail: overshoot"], sorted(found["sky130A"]))

    # Each cause of a node has its own bound and its own reason.
    asserts.equals(env, 3.38, found["sky130A"]["outp: PMOS forward bias"]["at_most"])
    asserts.equals(env, 1.16, found["sky130A"]["outp: overshoot"]["at_most"])
    forward = found["sky130A"]["outp: PMOS forward bias"]["why"]
    asserts.true(env, "forward-biases" in forward, forward)
    asserts.true(env, "as a PMOS's drain or source" in forward, forward)
    asserts.true(env, "decisions 3 and 7;" in forward, forward)
    asserts.false(env, "kicked past a rail" in forward, forward)
    past = found["sky130A"]["outp: overshoot"]["why"]
    asserts.true(env, "kicked past a rail" in past, past)
    asserts.true(env, "decisions 3, 7 and 11;" in past, past)
    asserts.false(env, "forward-biases" in past, past)
    for listed in ("X1:mid: overshoot", "fn: overshoot"):
        why = found["gf180mcuD"][listed]["why"]
        asserts.true(env, "past 3.63 V" in why, why)
        asserts.false(env, "forward-biases" in why, why)

    # Each PDK's reason for a PMOS's forward bias names a PMOS's junction,
    # gf180mcuD's against Ledare's estimate, whether or not a block lists
    # it.
    asserts.equals(env, 2.44, found["gf180mcuD"]["fn: PMOS forward bias"]["at_most"])
    forward = found["gf180mcuD"]["fn: PMOS forward bias"]["why"]
    asserts.true(env, "as a PMOS's drain or source" in forward, forward)
    asserts.true(env, "Ledare's rough estimate" in forward, forward)
    asserts.false(env, "kicked past a rail" in forward, forward)

    # Each with the stimulus that it depends on, and nothing that a test's
    # line of arguments can't hold.
    for pdk in found:
        for entry in found[pdk].values():
            asserts.true(env, "a gate's edge adds items" in entry["why"], entry["why"])
            asserts.false(env, "|" in entry["why"] or "\n" in entry["why"], entry["why"])

    # A node that a body diode clamps below vss, as the buck stage's lx:
    # its own reasons, which name the diode, not the gates' overlap.
    clamped = excursions({
        "gf180mcuD": {"lx": {"overshoot": 1.2}},
        "sky130A": {"lx": {"NMOS forward bias": 2.37, "overshoot": 1.37}},
    }, "dead times")
    for pdk, listed in (("gf180mcuD", "lx: overshoot"), ("sky130A", "lx: overshoot"), ("sky130A", "lx: NMOS forward bias")):
        why = clamped[pdk][listed]["why"]
        asserts.true(env, "body diode" in why, why)
        asserts.true(env, "dead times between them" in why, why)
        asserts.false(env, "overlap capacitance" in why, why)
    asserts.true(env, "0.3 V that SKY130's models cover" in clamped["sky130A"]["lx: NMOS forward bias"]["why"])
    gates = excursions({"sky130A": {"y": {"PMOS forward bias": 1.07}}}, "gates")
    why = gates["sky130A"]["y: PMOS forward bias"]["why"]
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
