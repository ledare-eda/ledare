# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Unit tests of what a sweep's BUILD file loads with: `grid`'s variants,
named by their fields and values, a quantity's unit with its number, and
what it refuses, two values of one name; and what `ledare_sweep` refuses of
its variants, and how it splits them into the block's fields and its
children's. A BUILD file that fails to load can't be a test's target, so
they call the functions that `grid` and `ledare_sweep` fail with
(`grid_variants`, `sweep_problem` in ledare/ledare.bzl), as
ledare/block_attributes_bzl_test.bzl calls block_attributes.bzl's."""

load("@bazel_skylib//lib:unittest.bzl", "asserts", "unittest")
load("//ledare:ledare.bzl", "grid_variants", "sweep_problem")
load(":sweep_parts.bzl", "sweep_child", "sweep_parts")

visibility(["//ledare/..."])

def _names_impl(ctx):
    """Each variant's name and its fields.

    Its name is its fields and values in the fields' order, a quantity's
    unit with its number, so that two units name two variants; its fields
    are as `json.encode` gives them.
    """
    env = unittest.begin(ctx)
    found = grid_variants({"wn": [{"um": 1}, {"nm": 1}]})
    asserts.equals(env, None, found.problem)
    asserts.equals(env, ["wn1nm", "wn1um"], sorted(found.variants))
    asserts.equals(env, json.encode({"wn": {"nm": 1}}), found.variants["wn1nm"])

    found = grid_variants({"wn": [{"um": 1.2}], "wp": [{"um": 2.5}, {"um": 3.0}]})
    asserts.equals(env, None, found.problem)
    asserts.equals(env, ["wn1p2um_wp2p5um", "wn1p2um_wp3p0um"], sorted(found.variants))
    asserts.equals(
        env,
        {"wn": {"um": 1.2}, "wp": {"um": 3.0}},
        json.decode(found.variants["wn1p2um_wp3p0um"]),
    )

    # A message, by its fields' names and values; a bool, a negative number
    # and a string as themselves.
    found = grid_variants({
        "input": [{"fingers": 8, "w": {"um": 16}}],
        "mode": ["fast"],
        "offset": [-0.5],
        "tap": [True, False],
    })
    asserts.equals(env, None, found.problem)
    asserts.equals(
        env,
        [
            "inputfingers8_w16um_modefast_offsetm0p5_tapfalse",
            "inputfingers8_w16um_modefast_offsetm0p5_taptrue",
        ],
        sorted(found.variants),
    )
    return unittest.end(env)

_names_test = unittest.make(_names_impl)

def _refused_impl(ctx):
    """What `grid` refuses, naming what to do.

    Two values that would name one variant, a value that can't name one,
    and no values.
    """
    env = unittest.begin(ctx)
    for axes, problem in [
        (
            {"mode": ["1", 1]},
            "grid: mode's values \"1\" and 1 both name the variant `mode1`: give the values in one unit, or name the variants in a dict",
        ),
        (
            {"tap": [True, "true"], "wp": [{"um": 2}]},
            "grid: tap's values true and \"true\" both name the variant `taptrue`: give the values in one unit, or name the variants in a dict",
        ),
        (
            {"input": [{"w": {"um": {"nested": 1}}}]},
            "grid: input's value {\"w\":{\"um\":{\"nested\":1}}} can't name a variant: name the variants in a dict",
        ),
        (
            {"area": [{"um^2": 1}]},
            "grid: area's value {\"um^2\":1} can't name a variant: name the variants in a dict",
        ),
        (
            {"wn": []},
            "grid: wn's values are [], not a list of one value or more",
        ),
        (
            {},
            "grid: give a field and its values, as `grid(wn = [{\"um\": 1.0}, {\"um\": 1.2}])`",
        ),
    ]:
        found = grid_variants(axes)
        asserts.equals(env, problem, found.problem)
        asserts.equals(env, {}, found.variants)
    return unittest.end(env)

_refused_test = unittest.make(_refused_impl)

def _sweep_impl(ctx):
    """What `ledare_sweep` refuses of its variants.

    None; a name that a target's can't be, or that its table can't read
    whole; fields that aren't a dict; and a name that would name its
    targets as the sweep's own are, `all`, `manifest`, `table`, or another
    variant's values'.
    """
    env = unittest.begin(ctx)
    asserts.equals(env, None, sweep_problem("s", {"base": "{}", "wide": json.encode({"wn": {"um": 1.5}})}))
    for variants, problem in [
        (
            {},
            "s: give its variants, `variants = {\"base\": json.encode({})}` or `grid(...)`",
        ),
        (
            {"a b": "{}"},
            "s: its variant's name \"a b\" isn't of letters, digits, `_`, `-` and `.` alone, which a target's name and its table read whole",
        ),
        (
            {"a": "[]"},
            "s: its variant a's fields are [], not a dict as `json.encode` gives it: `{\"a\": json.encode({...})}`",
        ),
        (
            {"all": "{}"},
            "s: its variant `all` would name its targets `s_all_...`, as the sweep's own `s_all` is named: name the variant otherwise",
        ),
        (
            {"table": "{}"},
            "s: its variant `table` would name its targets `s_table_...`, as the sweep's own `s_table` is named: name the variant otherwise",
        ),
        (
            {"values": "{}"},
            "s: its variant `values` would name its targets `s_values_...`, as the sweep's own `s_values_values` is named: name the variant otherwise",
        ),
        (
            {"values_x": "{}", "x": "{}"},
            "s: its variant `values_x` would name its targets `s_values_x_...`, as the sweep's own `s_values_x` is named: name the variant otherwise",
        ),
    ]:
        asserts.equals(env, problem, sweep_problem("s", variants))
    return unittest.end(env)

_sweep_test = unittest.make(_sweep_impl)

def _children_impl(ctx):
    """How a sweep splits its variants into the block's and its children's.

    By `sweep_parts`, and what it refuses of them. A field of `children` that a variant's dict sets, a dict, and a path of
    `clear` that begins with it are the child's, of which it makes a
    variant; the rest are the block's own, its text as given where it sets
    no child's. Refused: a child's field that isn't a dict; a clear of a
    child's field whole; a clear of no variant; and a variant whose child
    variant another variant's targets would be named as.
    """
    env = unittest.begin(ctx)
    children = {"second": "//blocks/buffer:inverter_x3"}
    found = sweep_parts(
        "s",
        {
            "base": "{\"first\": {}}",
            "tapless": "{}",
            "wide": json.encode({"second": {"wn": {"um": 3}}, "tail": 2}),
        },
        children,
        {"tapless": ["second.well_tap_between_rows", "pins"]},
    )
    asserts.equals(env, None, found.problem)
    asserts.equals(env, "{\"first\": {}}", found.variants["base"].fields)
    asserts.equals(env, {}, found.variants["base"].children)
    asserts.equals(env, json.encode({"tail": 2}), found.variants["wide"].fields)
    asserts.equals(env, [json.encode({"wn": {"um": 3}})], [child.fields for child in found.variants["wide"].children.values()])
    asserts.equals(env, ["second"], list(found.variants["wide"].children))
    asserts.equals(env, ["pins"], found.variants["tapless"].clear)
    asserts.equals(env, "{}", found.variants["tapless"].children["second"].fields)
    asserts.equals(env, ["well_tap_between_rows"], found.variants["tapless"].children["second"].clear)
    for variants, clear, problem in [
        (
            {"a": json.encode({"second": 3})},
            {},
            "s: its variant a sets its child's field `second` to 3, not a dict of the child's fields, which the sweep makes a variant of //blocks/buffer:inverter_x3 at",
        ),
        (
            {"a": "{}"},
            {"a": ["second"]},
            "s: its variant a clears its child's field `second`, which the build fills in from the child: clear the child's fields, `second.<field>`",
        ),
        (
            {"a": "{}"},
            {"b": ["pins"]},
            "s: its `clear` names \"b\", which is none of its variants (a)",
        ),
        (
            {"a": json.encode({"second": {}}), "a_child_second-": "{}"},
            {},
            "s: its variant `a_child_second-` would name its targets `s_a_child_second-_...`, as the sweep's own `s_a_child_second-` is named: name the variant otherwise",
        ),
    ]:
        asserts.equals(env, problem, sweep_problem("s", variants, children, clear))

    # A child variant's names end its field with `-`, which no field's name
    # holds: the targets of a child of `stage`, `<child>_...`, are none of a
    # child of `stage_facts`, nor is a variant named as a child but by it.
    stage = sweep_child("s", "a", "stage")
    stage_facts = sweep_child("s", "a", "stage_facts")
    asserts.equals(env, "s_a_child_stage-", stage.target)
    asserts.equals(env, "s_values_a_child_stage-", stage.values)
    asserts.equals(env, "s_a_child_stage_facts-", stage_facts.target)
    for name in (stage_facts.target, stage_facts.values):
        asserts.false(env, name.startswith(stage.target + "_") or name.startswith(stage.values + "_"), name)
    siblings = {"stage": "//p:stage", "stage_facts": "//p:stage"}
    asserts.equals(env, None, sweep_problem("s", {"a": json.encode({"stage": {}, "stage_facts": {}})}, siblings))
    asserts.equals(env, None, sweep_problem("s", {"a": json.encode({"second": {}}), "a_child_second": "{}"}, children))

    # Nor is a variant named as a target of a child's, `<child>_...`, nor of
    # a variant's values, `<values>_<pdk>`.
    asserts.equals(
        env,
        "s: its variant `wide_child_second-_facts` would be named `s_wide_child_second-_facts`, as a target of the sweep's own `s_wide_child_second-` is, `s_wide_child_second-_...`: name the variant otherwise",
        sweep_problem("s", {"wide": json.encode({"second": {}}), "wide_child_second-_facts": "{}"}, children),
    )
    asserts.equals(
        env,
        "s: its variant `values_x_gf180mcuD` would be named `s_values_x_gf180mcuD`, as a target of the sweep's own `s_values_x` is, `s_values_x_...`: name the variant otherwise",
        sweep_problem("s", {"values_x_gf180mcuD": "{}", "x": "{}"}),
    )

    # The names of the targets that a sweep declares of its own exceptions
    # file, which a variant may have where it names none.
    for variant in ("facts", "exceptions_extract", "estimates"):
        asserts.equals(env, None, sweep_problem("s", {variant: "{}"}))
        asserts.equals(
            env,
            "s: its variant `%s` would name its targets `s_%s_...`, as the sweep's own `s_%s` is named: name the variant otherwise" % (variant, variant, variant),
            sweep_problem("s", {variant: "{}"}, exceptions = True),
        )
    return unittest.end(env)

_children_test = unittest.make(_children_impl)

def sweep_bzl_test_suite(name):
    """The tests of a sweep's BUILD file's loading, and their suite.

    Each is `<name>_<case>`, and `name` is the suite.

    Args:
      name: The suite's name, which each test's starts with.
    """
    tests = {
        "children": _children_test,
        "names": _names_test,
        "refused": _refused_test,
        "sweep": _sweep_test,
    }
    for case, test in tests.items():
        test(name = "%s_%s" % (name, case))
    native.test_suite(
        name = name,
        tests = [":%s_%s" % (name, case) for case in tests],
    )
