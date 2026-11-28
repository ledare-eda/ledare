"""Unit tests of script.bzl's `schematic_problems` and
`shared_module_problems`: what a block's BUILD file fails to load with, of
how it states its schematic and of a schematic file that two blocks name. A
BUILD file that fails to load can't be a test's target, so they call the
functions, as listing_bzl_test.bzl calls listing.bzl's."""

load("@bazel_skylib//lib:unittest.bzl", "asserts", "unittest")
load("//ledare:users.bzl", "USERS")
load(":script.bzl", "schematic_problems", "shared_module_problems")

visibility(USERS)

def _problems(generator = None, schematic = None, parameters_type = None, srcs = []):
    return schematic_problems("cdac", generator, schematic, parameters_type, srcs)

def _one(env, problems, *parts):
    """Asserts that `problems` is one, holding each of `parts`."""
    asserts.equals(env, 1, len(problems), "%r is one problem" % (problems,))
    for part in parts:
        asserts.true(env, part in problems[0], "%r says %r" % (problems, part))

def _well_formed_impl(ctx):
    env = unittest.begin(ctx)

    # Python's, which names its class in its decorator, ...
    asserts.equals(env, [], _problems(generator = "cdac:cdac", srcs = ["cdac.py"]))

    # ... or any Bazel file label for a script or drawn schematic, with its
    # parameters' message, beside other sources.
    for extension in (".schi.star", ".schi"):
        asserts.equals(env, [], _problems(
            schematic = "cdac" + extension,
            parameters_type = "blocks.cdac.CdacParameters",
            srcs = ["cdac_bench.py", "cdac_spec.py"],
        ))
        for schematic in (
            ":cdac" + extension,
            "sub/cdac" + extension,
            "//:cdac" + extension,
            "//blocks/cdac:cdac" + extension,
            "//blocks/cdac:sub/cdac" + extension,
            Label("//blocks/cdac:cdac" + extension),
            Label("//blocks/cdac:sub/cdac" + extension),
            Label("@cdac" + extension),
            "Cdac_2" + extension,
        ):
            asserts.equals(env, [], _problems(schematic = schematic, parameters_type = "x.P"))
    return unittest.end(env)

_well_formed_test = unittest.make(_well_formed_impl)

def _one_schematic_impl(ctx):
    env = unittest.begin(ctx)
    _one(
        env,
        _problems(generator = "cdac:cdac", schematic = "cdac.schi.star", parameters_type = "x.P"),
        "generator and schematic: cdac names both; its schematic is a file, a drawn schematic, `schematic = \"cdac.schi\"`, or a script, `schematic = \"cdac.schi.star\"`; or Python's, `generator = \"cdac:cdac\"`",
    )
    _one(env, _problems(generator = "cdac:cdac", schematic = "cdac.schi", parameters_type = "x.P"), "generator and schematic: cdac names both;")
    _one(env, _problems(), "generator and schematic: cdac names neither;")
    return unittest.end(env)

_one_schematic_test = unittest.make(_one_schematic_impl)

def _script_impl(ctx):
    env = unittest.begin(ctx)

    # A schematic file is a `.schi` or a `.schi.star` file label: a later
    # format is another extension of the same attribute.
    for schematic in (
        "cdac.py",
        "cdac.stk",
        "cdac.sch",
        "sub/cdac.py",
        "//blocks/cdac:cdac.py",
        123,
    ):
        _one(
            env,
            _problems(schematic = schematic, parameters_type = "x.P"),
            "schematic: cdac's schematic is %r" % (schematic,),
            "a drawn schematic, `<name>.schi`, or a script, `<name>.schi.star`",
        )

    # A script names its dialect: a bare `.star` is refused for it, and a
    # procedural layout's name is a layout's.
    _one(
        env,
        _problems(schematic = "cdac.star", parameters_type = "x.P"),
        "schematic: cdac's schematic is \"cdac.star\", but a script names its dialect, so that a reader knows which host runs it: a schematic script is `<name>.schi.star`, as `schematic = \"cdac.schi.star\"`",
    )
    _one(
        env,
        _problems(schematic = "sub/cdac.star", parameters_type = "x.P"),
        "schematic: cdac's schematic is \"sub/cdac.star\", but a script names its dialect, so that a reader knows which host runs it: a schematic script is `<name>.schi.star`, as `schematic = \"sub/cdac.schi.star\"`",
    )
    _one(
        env,
        _problems(schematic = "//blocks/cdac:cdac.star", parameters_type = "x.P"),
        "schematic: cdac's schematic is \"//blocks/cdac:cdac.star\", but a script names its dialect, so that a reader knows which host runs it: a schematic script is `<name>.schi.star`, as `schematic = \"//blocks/cdac:cdac.schi.star\"`",
    )
    _one(
        env,
        _problems(schematic = "cdac.stk.star", parameters_type = "x.P"),
        "schematic: cdac's schematic is \"cdac.stk.star\", a procedural layout by its name, `.stk.star`, which is a block's `layout`",
    )
    _one(
        env,
        _problems(schematic = "//blocks/cdac:cdac.stk.star", parameters_type = "x.P"),
        "schematic: cdac's schematic is \"//blocks/cdac:cdac.stk.star\", a procedural layout by its name, `.stk.star`, which is a block's `layout`",
    )

    # Whose basename names the generated module.
    for stem in ("3a", "_cdac", "c-dac", "c.dac", ""):
        _one(
            env,
            _problems(schematic = stem + ".schi.star", parameters_type = "x.P"),
            "schematic: cdac's script is %r, whose name without `.schi.star`, %r, is no module's name" % (stem + ".schi.star", stem),
        )
        _one(
            env,
            _problems(schematic = stem + ".schi", parameters_type = "x.P"),
            "schematic: cdac's drawn schematic is %r, whose name without `.schi`, %r, is no module's name" % (stem + ".schi", stem),
        )
    _one(
        env,
        _problems(schematic = "//blocks/cdac:sub/3a.schi.star", parameters_type = "x.P"),
        "schematic: cdac's script is \"//blocks/cdac:sub/3a.schi.star\", whose name without `.schi.star`, \"3a\", is no module's name",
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
            _problems(schematic = stem + ".schi.star", parameters_type = "x.P"),
            "schematic: cdac's script is %r, whose name without `.schi.star`, %r, is a keyword of Python's" % (stem + ".schi.star", stem),
        )
    _one(
        env,
        _problems(schematic = "class.schi", parameters_type = "x.P"),
        "schematic: cdac's drawn schematic is \"class.schi\", whose name without `.schi`, \"class\", is a keyword of Python's",
    )

    # Its soft keywords can.
    for stem in ("match", "case", "type"):
        asserts.equals(env, [], _problems(schematic = stem + ".schi.star", parameters_type = "x.P"))
        asserts.equals(env, [], _problems(schematic = stem + ".schi", parameters_type = "x.P"))

    # Nor what the module imports, which the generator would hide: the
    # generator's class and the parameters' class, the message's name.
    for stem, parameters_type in (("ScriptGenerator", "x.P"), ("CdacParameters", "blocks.cdac.CdacParameters")):
        _one(
            env,
            _problems(schematic = stem + ".schi.star", parameters_type = parameters_type),
            "whose name without `.schi.star`, %r, is a name that the module that the build writes of it imports" % stem,
        )
        _one(
            env,
            _problems(schematic = stem + ".schi", parameters_type = parameters_type),
            "whose name without `.schi`, %r, is a name that the module that the build writes of it imports" % stem,
            "rename the drawn schematic",
        )
    asserts.equals(env, [], _problems(schematic = "cdac_parameters.schi.star", parameters_type = "blocks.cdac.CdacParameters"))
    return unittest.end(env)

_python_name_test = unittest.make(_python_name_impl)

def _parameters_type_impl(ctx):
    env = unittest.begin(ctx)
    _one(
        env,
        _problems(generator = "cdac:cdac", parameters_type = "x.P"),
        "parameters_type: cdac's schematic is Python's, `generator = \"cdac:cdac\"`",
        "parameters_type is a schematic file's alone",
    )
    _one(
        env,
        _problems(schematic = "cdac.schi.star"),
        "parameters_type: cdac's schematic is a script, \"cdac.schi.star\", which names no class of its parameters",
    )
    _one(
        env,
        _problems(schematic = "cdac.schi"),
        "parameters_type: cdac's schematic is a drawn schematic, \"cdac.schi\", which names no class of its parameters",
    )
    _one(env, _problems(schematic = "cdac.schi.star", parameters_type = ["x.P"]), "parameters_type: cdac's parameters_type is a list")
    return unittest.end(env)

_parameters_type_test = unittest.make(_parameters_type_impl)

def _generated_module_impl(ctx):
    env = unittest.begin(ctx)

    # The build writes `cdac.py`, which no source of the block's may be.
    _one(
        env,
        _problems(schematic = "cdac.schi.star", parameters_type = "x.P", srcs = ["cdac.py", "cdac_spec.py"]),
        "srcs: cdac names cdac.py, but the build writes the module of the script cdac.schi.star's generator under that name",
    )
    _one(
        env,
        _problems(schematic = "cdac.schi", parameters_type = "x.P", srcs = ["cdac.py"]),
        "srcs: cdac names cdac.py, but the build writes the module of the drawn schematic cdac.schi's generator under that name",
    )

    # Each problem is given.
    problems = _problems(schematic = "3a.schi.star", srcs = ["3a.py"])
    asserts.equals(env, 3, len(problems), "%r are three" % (problems,))
    return unittest.end(env)

_generated_module_test = unittest.make(_generated_module_impl)

# The OTA's case: `ota_low_offset` names `ota.schi`, whose module :ota made.
_CHILDREN = {"first": "//blocks/inverter:inverter"}

def _found(kind = "generated_module", script = "ota.schi", parameters_type = "blocks.ota.OtaParameters", children = _CHILDREN):
    return struct(
        name = "ota_schematic_module",
        kind = kind,
        first = "ota",
        script = script,
        parameters_type = parameters_type,
        children = children,
    )

def _shared(found, parameters_type = "blocks.ota.OtaParameters", children = _CHILDREN, schematic = "ota.schi"):
    return shared_module_problems("ota_low_offset", schematic, parameters_type, children, found)

def _shared_module_impl(ctx):
    env = unittest.begin(ctx)

    # The first block that names a file has no module to share; a later one
    # of the same parameters and children shares it.
    asserts.equals(env, [], _shared(None))
    asserts.equals(env, [], _shared(_found()))
    asserts.equals(env, [], _shared(_found(children = {}), children = {}))

    # A later one of other parameters or children can't: the module imports
    # one class and one generator a child.
    _one(
        env,
        _shared(_found(), parameters_type = "blocks.ota.OtaLowOffsetParameters"),
        "parameters_type: ota_low_offset's is \"blocks.ota.OtaLowOffsetParameters\", but it shares \"ota.schi\" with ota, whose is \"blocks.ota.OtaParameters\"",
        "so blocks that share a file share their parameters_type",
    )
    _one(
        env,
        _shared(_found(), children = {"first": "//blocks/inverter:inverter_x3"}),
        "children: ota_low_offset's are `first`: //blocks/inverter:inverter_x3, but it shares \"ota.schi\" with ota, whose are `first`: //blocks/inverter:inverter",
        "so blocks that share a file share their children",
    )
    _one(env, _shared(_found(), children = {}), "children: ota_low_offset's are none, but it shares")
    asserts.equals(env, 2, len(_shared(_found(), parameters_type = "x.P", children = {})), "both are given")

    # A file of the same name and another kind, or from another package, would
    # write the same module.
    _one(
        env,
        _shared(_found(script = "ota.schi.star"), schematic = "ota.schi"),
        "schematic: ota_low_offset names \"ota.schi\", and ota names \"ota.schi.star\", whose generators' modules would both be `ota.py`: rename one",
    )
    _one(
        env,
        _shared(_found(script = "//blocks/ota:ota.schi"), schematic = "ota.schi"),
        "schematic: ota_low_offset names \"ota.schi\", and ota names \"//blocks/ota:ota.schi\", whose generators' modules would both be `ota.py`: rename one",
    )
    _one(
        env,
        _shared(_found(script = "sub/ota.schi"), schematic = "ota.schi"),
        "schematic: ota_low_offset names \"ota.schi\", and ota names \"sub/ota.schi\", whose generators' modules would both be `ota.py`: rename one",
    )

    # A target of the module's name that the build didn't make of a file.
    _one(
        env,
        _shared(_found(kind = "py_library")),
        "schematic: ota_low_offset's drawn schematic, \"ota.schi\", makes its generator's module as `ota_schematic_module`, but the package has a target of that name already, a py_library",
    )
    return unittest.end(env)

_shared_module_test = unittest.make(_shared_module_impl)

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
        "shared_module": _shared_module_test,
        "well_formed": _well_formed_test,
    }
    for case, test in tests.items():
        test(name = "%s_%s" % (name, case))
    native.test_suite(
        name = name,
        tests = [":%s_%s" % (name, case) for case in tests],
    )
