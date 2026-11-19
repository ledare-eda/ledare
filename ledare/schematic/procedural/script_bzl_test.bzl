"""Unit tests of script.bzl's `schematic_problems`: what a block's BUILD
file fails to load with, of how it states its schematic. A BUILD file that
fails to load can't be a test's target, so they call the function, as
listing_bzl_test.bzl calls listing.bzl's."""

load("@bazel_skylib//lib:unittest.bzl", "asserts", "unittest")
load("//ledare:users.bzl", "USERS")
load(":script.bzl", "schematic_problems")

visibility(USERS)

def _problems(generator = None, schematic = None, parameters_type = None, srcs = [], layout_py_srcs = []):
    return schematic_problems("cdac", generator, schematic, parameters_type, srcs, layout_py_srcs)

def _one(env, problems, *parts):
    """Asserts that `problems` is one, holding each of `parts`."""
    asserts.equals(env, 1, len(problems), "%r is one problem" % (problems,))
    for part in parts:
        asserts.true(env, part in problems[0], "%r says %r" % (problems, part))

def _well_formed_impl(ctx):
    env = unittest.begin(ctx)

    # Python's, which names its class in its decorator, ...
    asserts.equals(env, [], _problems(generator = "cdac:cdac", srcs = ["cdac.py"]))

    # ... or a script, with its parameters' message, beside other sources.
    asserts.equals(env, [], _problems(
        schematic = "cdac.star",
        parameters_type = "blocks.cdac.CdacParameters",
        srcs = ["cdac_bench.py", "cdac_spec.py"],
        layout_py_srcs = ["cdac_layout.py"],
    ))
    asserts.equals(env, [], _problems(schematic = "Cdac_2.star", parameters_type = "x.P"))
    return unittest.end(env)

_well_formed_test = unittest.make(_well_formed_impl)

def _one_schematic_impl(ctx):
    env = unittest.begin(ctx)
    _one(
        env,
        _problems(generator = "cdac:cdac", schematic = "cdac.star", parameters_type = "x.P"),
        "generator and schematic: cdac names both; its schematic is a script, `schematic = \"cdac.star\"`, or Python's, `generator = \"cdac:cdac\"`",
    )
    _one(env, _problems(), "generator and schematic: cdac names neither;")
    return unittest.end(env)

_one_schematic_test = unittest.make(_one_schematic_impl)

def _script_impl(ctx):
    env = unittest.begin(ctx)

    # A script is a `.star` file in the block's package: a later format is
    # another extension of the same attribute.
    for schematic in ("cdac.py", "cdac.stk", "sub/cdac.star", ":cdac.star", "//blocks/cdac:cdac.star"):
        _one(env, _problems(schematic = schematic, parameters_type = "x.P"), "schematic: cdac's schematic is %r" % schematic, "`<name>.star`")

    # Whose name names the generated module.
    for stem in ("3a", "_cdac", "c-dac", "c.dac", ""):
        _one(
            env,
            _problems(schematic = stem + ".star", parameters_type = "x.P"),
            "schematic: cdac's script is %r, whose name without `.star`, %r, is no module's name" % (stem + ".star", stem),
        )
    return unittest.end(env)

_script_test = unittest.make(_script_impl)

def _python_name_impl(ctx):
    env = unittest.begin(ctx)

    # The name names a Python module and the generator in it, which none of
    # Python's keywords can.
    for stem in ("class", "None", "await", "import", "lambda"):
        _one(
            env,
            _problems(schematic = stem + ".star", parameters_type = "x.P"),
            "schematic: cdac's script is %r, whose name without `.star`, %r, is a keyword of Python's" % (stem + ".star", stem),
        )

    # Its soft keywords can.
    for stem in ("match", "case", "type"):
        asserts.equals(env, [], _problems(schematic = stem + ".star", parameters_type = "x.P"))

    # Nor what the module imports, which the generator would hide: the
    # generator's class and the parameters' class, the message's name.
    for stem, parameters_type in (("ScriptGenerator", "x.P"), ("CdacParameters", "blocks.cdac.CdacParameters")):
        _one(
            env,
            _problems(schematic = stem + ".star", parameters_type = parameters_type),
            "whose name without `.star`, %r, is a name that the module that the build writes of it imports" % stem,
        )
    asserts.equals(env, [], _problems(schematic = "cdac_parameters.star", parameters_type = "blocks.cdac.CdacParameters"))
    return unittest.end(env)

_python_name_test = unittest.make(_python_name_impl)

def _parameters_type_impl(ctx):
    env = unittest.begin(ctx)
    _one(
        env,
        _problems(generator = "cdac:cdac", parameters_type = "x.P"),
        "parameters_type: cdac's schematic is Python's, `generator = \"cdac:cdac\"`",
    )
    _one(
        env,
        _problems(schematic = "cdac.star"),
        "parameters_type: cdac's schematic is a script, \"cdac.star\", which names no class of its parameters",
    )
    _one(env, _problems(schematic = "cdac.star", parameters_type = ["x.P"]), "parameters_type: cdac's parameters_type is a list")
    return unittest.end(env)

_parameters_type_test = unittest.make(_parameters_type_impl)

def _generated_module_impl(ctx):
    env = unittest.begin(ctx)

    # The build writes `cdac.py`, which no source of the block's may be.
    _one(
        env,
        _problems(schematic = "cdac.star", parameters_type = "x.P", srcs = ["cdac.py", "cdac_spec.py"]),
        "srcs: cdac names cdac.py, but the build writes the module of the script cdac.star's generator under that name",
    )
    _one(
        env,
        _problems(schematic = "cdac.star", parameters_type = "x.P", layout_py_srcs = ["cdac.py"]),
        "layout_py_srcs: cdac names cdac.py",
    )

    # Each problem is given.
    problems = _problems(schematic = "3a.star", srcs = ["3a.py"])
    asserts.equals(env, 3, len(problems), "%r are three" % (problems,))
    return unittest.end(env)

_generated_module_test = unittest.make(_generated_module_impl)

def script_bzl_test_suite(name):
    """The tests of script.bzl, `<name>_<case>` each, and `name`, a suite.

    Args:
      name: The suite's name, which each test's starts with.
    """
    tests = {
        "generated_module": _generated_module_test,
        "one_schematic": _one_schematic_test,
        "parameters_type": _parameters_type_test,
        "python_name": _python_name_test,
        "script": _script_test,
        "well_formed": _well_formed_test,
    }
    for case, test in tests.items():
        test(name = "%s_%s" % (name, case))
    native.test_suite(
        name = name,
        tests = [":%s_%s" % (name, case) for case in tests],
    )
