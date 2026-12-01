# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Unit tests of listing.bzl: what loading a BUILD file fails on for
`unsimulated`, `declined_estimates`, `estimate_overrides`, and
`transient_figures`, and the lines that their actions, tests and tables read."""

load("@bazel_skylib//lib:unittest.bzl", "asserts", "unittest")
load(":internal.bzl", "INTERNAL")
load(":listing.bzl", "ESTIMATES", "estimate_arguments", "estimate_figure_arguments", "estimate_problems", "estimate_reason_arguments", "planned_estimate_arguments", "sweep_estimate_arguments", "transient_figure_arguments", "transient_figure_problems", "unsimulated_arguments", "unsimulated_problems")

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
    _one(env, unsimulated_problems("t", ["monte_carlo"]), "unsimulated: t's is a list, not a dict")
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

# Estimates of the tests' own: a mismatch of gf180mcuD's, one of both
# PDKs', a finger's stress of gf180mcuD's, and of sky130A's check figures,
# which no spec check reads, one of several figures, one of one and a rule,
# which states none.
_ESTIMATES = {
    "estimated_both": struct(pdks = ["gf180mcuD", "sky130A"], fills = "mismatch", answers = "", figures = [], unit = "% um"),
    "estimated_column": struct(pdks = ["sky130A"], fills = "signoff", answers = "electromigration", figures = [], unit = "times", plans = True),
    "estimated_fraction": struct(pdks = ["sky130A"], fills = "signoff", answers = "tap_contacts", figures = [], unit = "%"),
    "estimated_mismatch": struct(pdks = ["gf180mcuD"], fills = "mismatch", answers = "", figures = [], unit = "% um"),
    "estimated_rule": struct(pdks = ["sky130A"], fills = "signoff", answers = "voltages", figures = ["core: nmos", "core: pmos"], unit = "V"),
    "estimated_stress": struct(pdks = ["gf180mcuD"], fills = "stress", answers = "", figures = [], unit = "times the coefficients"),
    "estimated_well": struct(pdks = ["sky130A"], fills = "signoff", answers = "well_bias", figures = [], unit = ""),
}

def _taken(declined = {}, overrides = {}, processes = ["gf180mcuD", "sky130A"], spec = True, layout = True):
    return estimate_problems("t", processes, declined, overrides, spec = spec, layout = layout, estimates = _ESTIMATES)

def _override(value = 2.5, why = _WHY):
    return {"value": value, "why": why}

def _estimates_impl(ctx):
    """What a block declines and overrides of Ledare's estimates, and its lines.

    An estimate that one of its PDKs has, each with why, an override's
    value a number above 0 of the estimate's one figure, by a PDK that has
    it, and none both declined and overridden; the actions' lines without
    the reasons, of the PDK and what it reads, and the tests' and tables'
    with them.
    """
    env = unittest.begin(ctx)
    asserts.equals(env, [], _taken())
    asserts.equals(env, [], _taken(
        declined = {"estimated_mismatch": _WHY, "estimated_rule": _WHY},
        overrides = {"sky130A": {"estimated_both": _override(3)}},
    ))
    _one(env, _taken(declined = ["estimated_mismatch"]), "declined_estimates: t's is a list, not a dict")
    _one(env, _taken(overrides = []), "estimate_overrides: t's is a list, not a dict")
    _one(env, _taken(declined = {"estimated_none": _WHY}), "declined_estimates: t's estimated_none is no estimate of Ledare's; those are estimated_both, estimated_column, estimated_fraction, estimated_mismatch, estimated_rule, estimated_stress, estimated_well")
    _one(env, _taken(declined = {"estimated_rule": _WHY}, processes = ["gf180mcuD"]), "declined_estimates: t's estimated_rule is no estimate of gf180mcuD: it is sky130A's")
    _one(env, _taken(declined = {"estimated_mismatch": _WHY}, spec = False), "is a mismatch, which only a spec's Monte Carlo samples deal, but the block has no spec")
    _one(env, _taken(declined = {"estimated_well": _WHY}, layout = False), "declined_estimates: t's estimated_well is a check's figure, which only a layout's checks hold, but the block has no layout")

    # A finger's stress, which only an extracted netlist's fingers take:
    # declined or scaled where the block has a spec and a layout alone.
    asserts.equals(env, [], _taken(
        declined = {"estimated_stress": _WHY},
    ))
    asserts.equals(env, [], _taken(
        overrides = {"gf180mcuD": {"estimated_stress": _override(0.5)}},
    ))
    _one(env, _taken(declined = {"estimated_stress": _WHY}, spec = False), "declined_estimates: t's estimated_stress is a finger's stress, which only a spec's simulations after layout give, but the block has no spec")
    _one(env, _taken(declined = {"estimated_stress": _WHY}, layout = False), "declined_estimates: t's estimated_stress is a finger's stress, which only a spec's simulations after layout give, but the block has no layout")
    _one(env, _taken(overrides = {"gf180mcuD": {"estimated_stress": _override(0.5)}}, layout = False), "estimate_overrides: t on gf180mcuD: estimated_stress is a finger's stress, which only a spec's simulations after layout give, but the block has no layout")
    asserts.equals(env, [], _taken(declined = {"estimated_well": _WHY}))
    _one(env, _taken(overrides = {"sky130A": {"estimated_well": _override()}}), "estimate_overrides: t on sky130A: estimated_well is a rule, which states no figure to give in its place")
    asserts.equals(env, [], _taken(overrides = {"sky130A": {
        "estimated_fraction": _override(2),
        "estimated_rule": _override(value = {"core: pmos": 2.0}),
    }}))
    for value, part in [
        (2.0, "has value 2.0, but estimated_rule has several figures, core: nmos, core: pmos: give value as a dict"),
        ({}, "has value {}, but estimated_rule has several figures"),
        ({"thick_oxide: pmos": 5.0}, "names \"thick_oxide: pmos\", which is no figure of estimated_rule; its figures are core: nmos, core: pmos"),
        ({"core: pmos": 0}, "gives core: pmos 0, not a number above 0 in V"),
    ]:
        _one(env, _taken(overrides = {"sky130A": {"estimated_rule": _override(value = value)}}), "estimate_overrides: t on sky130A: estimated_rule " + part)
    _one(env, _taken(declined = {"estimated_mismatch": " "}), "declined_estimates: t's estimated_mismatch has a why that is blank")
    _one(env, _taken(declined = {"estimated_mismatch": "a\nb"}), "has a why that has a line feed")
    _one(env, _taken(overrides = {"tt": {"estimated_mismatch": _override()}}), "estimate_overrides: t on tt: it has no parameters on tt, only on gf180mcuD, sky130A")
    _one(env, _taken(overrides = {"gf180mcuD": {}}), "estimate_overrides: t on gf180mcuD is {}, not a dict")
    _one(env, _taken(overrides = {"sky130A": {"estimated_mismatch": _override()}}), "estimate_overrides: t on sky130A: estimated_mismatch is no estimate of sky130A: it is gf180mcuD's")
    _one(env, _taken(
        declined = {"estimated_both": _WHY},
        overrides = {"sky130A": {"estimated_both": _override()}},
    ), "estimated_both is declined too: a block declines an estimate or gives its own figure in its place, not both")
    for entry, part in [
        (2.5, "is a float, not a dict of value and why"),
        ({"at_most": 2, "value": 2.5, "why": _WHY}, "has at_most, which no override takes"),
        ({"why": _WHY}, "has no value"),
        ({"value": 2.5}, "has no why"),
        (_override(why = ""), "has a why that is blank"),
        (_override(why = "a\rb"), "has a why that has a carriage return"),
        (_override(value = {"core: pmos": 0.3}), "names core: pmos, but estimated_mismatch has one figure, named by the estimate alone: give value as a number in % um"),
        (_override(value = 0), "has value 0, not a number above 0 in % um"),
        (_override(value = -1.0), "has value -1.0, not a number above 0"),
        (_override(value = "2.5"), "has value \"2.5\", not a number"),
    ]:
        _one(env, _taken(overrides = {"gf180mcuD": {"estimated_mismatch": entry}}), "estimate_overrides: t on gf180mcuD: estimated_mismatch " + part)

    # The actions get the names and values of what they read alone, of
    # their PDK; the tests, tables and sign-off data action the reasons of
    # their PDKs.
    declined = {"estimated_both": "why | this", "estimated_mismatch": _WHY, "estimated_rule": "another"}
    overrides = {"sky130A": {"estimated_both": _override(3, "its own")}}
    asserts.equals(env, [
        "--declined-estimate=estimated_both",
        "--declined-estimate=estimated_mismatch",
    ], estimate_arguments(declined, overrides, "gf180mcuD", "mismatch", estimates = _ESTIMATES))
    asserts.equals(env, ["--estimate-override=estimated_both|3"], estimate_arguments({"estimated_mismatch": _WHY, "estimated_rule": "another"}, overrides, "sky130A", "mismatch", estimates = _ESTIMATES))
    asserts.equals(env, ["--estimate-override=estimated_mismatch|2.5"], estimate_arguments({}, {"gf180mcuD": {"estimated_mismatch": _override()}}, "gf180mcuD", "mismatch", estimates = _ESTIMATES))
    asserts.equals(env, ["--declined-estimate=estimated_rule"], estimate_arguments(declined, overrides, "sky130A", "signoff", estimates = _ESTIMATES))
    asserts.equals(env, [], estimate_arguments({}, {}, "gf180mcuD", "mismatch", estimates = _ESTIMATES))
    asserts.equals(env, [
        "--declined-estimate=estimated_both|why | this",
        "--declined-estimate=estimated_mismatch|" + _WHY,
    ], estimate_reason_arguments(declined, overrides, ["gf180mcuD"], estimates = _ESTIMATES))
    asserts.equals(env, [
        "--declined-estimate=estimated_both|why | this",
        "--declined-estimate=estimated_rule|another",
        "--estimate-override=sky130A|estimated_both|its own",
    ], estimate_reason_arguments(declined, overrides, ["sky130A"], estimates = _ESTIMATES))

    # A test gets those of what its check reads alone: a spec's, the
    # mismatches; a check's, those of the fields of the catalogue that it
    # reads, and their figures, which reach no action.
    asserts.equals(env, [
        "--declined-estimate=estimated_both|why | this",
        "--estimate-override=sky130A|estimated_both|its own",
    ], estimate_reason_arguments(declined, overrides, ["sky130A"], reads = ["mismatch"], estimates = _ESTIMATES))
    checked = {"sky130A": {
        "estimated_both": _override(3, "its own"),
        "estimated_fraction": _override(2, "a fraction"),
        "estimated_rule": _override({"core: nmos": 1.9, "core: pmos": 2.0}, "a figure"),
    }}
    asserts.equals(env, [
        "--declined-estimate=estimated_rule|another",
        "--estimate-override=sky130A|estimated_rule|a figure",
    ], estimate_reason_arguments(declined, checked, ["sky130A"], reads = ["voltages"], estimates = _ESTIMATES))
    asserts.equals(env, [
        "--estimate-figure=sky130A|estimated_rule|core: nmos|1.9",
        "--estimate-figure=sky130A|estimated_rule|core: pmos|2.0",
    ], estimate_figure_arguments(checked, ["sky130A"], reads = ["voltages"], estimates = _ESTIMATES))
    asserts.equals(env, [
        "--estimate-figure=sky130A|estimated_fraction||2",
        "--estimate-figure=sky130A|estimated_rule|core: nmos|1.9",
        "--estimate-figure=sky130A|estimated_rule|core: pmos|2.0",
    ], estimate_figure_arguments(checked, ["sky130A", "gf180mcuD"], estimates = _ESTIMATES))

    # The pool's actions get the names and values of what its planning
    # reads alone, of their PDK, without reasons; the electromigration
    # test gets its reason and its figure, as of a check's.
    asserts.equals(env, ["--declined-estimate=estimated_column"], planned_estimate_arguments(
        {"estimated_column": _WHY, "estimated_mismatch": _WHY, "estimated_rule": "another"},
        {},
        "sky130A",
        estimates = _ESTIMATES,
    ))
    planned = {"sky130A": {"estimated_column": _override(0.5, "its derating"), "estimated_fraction": _override(2)}}
    asserts.equals(env, [], _taken(overrides = {"sky130A": {"estimated_column": _override(1)}}))
    _one(env, _taken(overrides = {"sky130A": {"estimated_column": _override(1.5)}}), "estimate_overrides: t on sky130A: estimated_column has value 1.5, above 1 in times: a column above the PDK's hottest holds no wire or cut more loosely than the hottest")
    asserts.equals(env, ["--estimate-override=estimated_column|0.5"], planned_estimate_arguments({}, planned, "sky130A", estimates = _ESTIMATES))
    asserts.equals(env, [], planned_estimate_arguments({"estimated_column": _WHY}, planned, "gf180mcuD", estimates = _ESTIMATES))
    asserts.equals(env, ["--estimate-figure=sky130A|estimated_column||0.5"], estimate_figure_arguments(planned, ["sky130A"], reads = ["electromigration"], estimates = _ESTIMATES))
    asserts.equals(env, ["--estimate-override=sky130A|estimated_column|its derating"], estimate_reason_arguments({}, planned, ["sky130A"], reads = ["electromigration"], estimates = _ESTIMATES))

    # Ledare's own: the column above 90 °C alone is read by the pool's
    # planning, not licon's figure, which only the check holds.
    asserts.equals(env, ["--declined-estimate=estimated_electromigration_at_125c"], planned_estimate_arguments(
        {"estimated_electromigration_at_125c": _WHY, "estimated_licon_electromigration": _WHY},
        {},
        "sky130A",
    ))
    asserts.true(env, ESTIMATES["estimated_electromigration_at_125c"].plans)
    asserts.false(env, ESTIMATES["estimated_licon_electromigration"].plans)

    # A sweep gets what each process's spec checks and pool get, after the
    # process: no estimate of a check's figure that no planning reads,
    # though it be a figure of several, nor one of another process.
    asserts.equals(env, [
        "--declined-estimate=gf180mcuD|estimated_mismatch",
        "--estimate-override=sky130A|estimated_both|3",
        "--estimate-override=sky130A|estimated_column|0.5",
    ], sweep_estimate_arguments(
        {"estimated_mismatch": _WHY, "estimated_rule": "another"},
        {"sky130A": {
            "estimated_both": _override(3),
            "estimated_column": _override(0.5),
            "estimated_rule": _override(value = {"core: pmos": 0.3}),
        }},
        ["gf180mcuD", "sky130A"],
        estimates = _ESTIMATES,
    ))
    return unittest.end(env)

_estimates_test = unittest.make(_estimates_impl)

def _transient(transient_figures, layout = True):
    return transient_figure_problems("t", ["gf180mcuD", "sky130A"], transient_figures, layout = layout)

def _figure(peak = 1.05, duty = 0.05, why = _WHY):
    return {"duty": duty, "peak": peak, "why": why}

def _transient_figures_impl(ctx):
    """A block's own figures for its devices' transients, and their lines.

    By a PDK of the block's and a device class, a peak above 1, a duty
    above 0 and below 1 and why, in a block with a layout; their lines,
    with the reasons, for the voltage test, the sweep, the table and the
    sign-off view's manual data action alone.
    """
    env = unittest.begin(ctx)
    asserts.equals(env, [], _transient({}))
    asserts.equals(env, [], _transient({"gf180mcuD": {"core": _figure()}, "sky130A": {"core": _figure(peak = 1.1)}}))
    _one(env, _transient({"gf180mcuD": {"core": _figure()}}, layout = False), "has no layout")
    _one(env, _transient({"ihp": {"core": _figure()}}), "on ihp", "only on gf180mcuD, sky130A")
    _one(env, _transient({"sky130A": {}}), "not a dict from each device class")
    _one(env, _transient({"sky130A": {"co|re": _figure()}}), "isn't a device class's name")
    _one(env, _transient({"sky130A": {"core": _figure(peak = 1)}}), "has peak 1, not a number above 1")
    _one(env, _transient({"sky130A": {"core": _figure(duty = 0)}}), "has duty 0, not a fraction above 0 and below 1")
    _one(env, _transient({"sky130A": {"core": _figure(duty = 1.0)}}), "has duty 1.0, not a fraction")
    _one(env, _transient({"sky130A": {"core": _figure(why = " ")}}), "has a why that is blank")
    _one(env, _transient({"sky130A": {"core": _figure(why = "a\nb")}}), "has a why that has a line feed")
    _one(env, _transient({"sky130A": {"core": {"peak": 1.1, "why": _WHY}}}), "has no duty")
    _one(env, _transient({"sky130A": {"core": dict(_figure(), at_most = 1.1)}}), "has at_most, which no figure takes")

    asserts.equals(env, [
        "--transient-figure=sky130A|core|1.1|0.05|" + _WHY,
        "--transient-figure=sky130A|thick_oxide|1.05|0.1|" + _WHY,
    ], transient_figure_arguments({
        "gf180mcuD": {"core": _figure()},
        "sky130A": {"core": _figure(peak = 1.1), "thick_oxide": _figure(duty = 0.1)},
    }, ["sky130A"]))
    asserts.equals(env, [], transient_figure_arguments({}, ["sky130A"]))
    return unittest.end(env)

_transient_figures_test = unittest.make(_transient_figures_impl)

def listing_bzl_test_suite(name):
    """The tests of listing.bzl, `<name>_<case>` each, and `name`, a suite.

    Each target is named for its case, so that a failure says which.

    Args:
      name: The suite's name, which each test's starts with.
    """
    tests = {
        "estimates": _estimates_test,
        "transient_figures": _transient_figures_test,
        "unsimulated": _unsimulated_test,
    }
    for case, test in tests.items():
        test(name = "%s_%s" % (name, case))
    native.test_suite(
        name = name,
        tests = [":%s_%s" % (name, case) for case in tests],
    )
