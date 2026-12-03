# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The sign-off checks' test fixtures' pools, by the pool rules that a block's
run (ledare/spec/simulation.bzl; proposals/done/bazel_sweeps.md, the lead's decision
10): a fixture is a circuit that a test's Python builds, not a block, with its
spec of data's hooks, its parameters and its use's requirements on a process,
which a test-only generator writes as a build's action (pool_inputs.py,
`signoff_fixture`); the electromigration check's pool, the hot carrier check's
pool of channels and the symmetry check's calibration are the rules' targets on
it (`fixture`), which a block's pools are too, of the same actions; and its
readings, each check's file, are written by the readings' programs that a
block's readings' actions run, which its tests and its recordings' recorder
read (`signoff_fixture_pools`, `signoff_fixture_symmetry`)."""

load("@rules_python//python:py_binary.bzl", "py_binary")
load("@rules_python//python:py_test.bzl", "py_test")
load("//ledare:dependency_test.bzl", "no_judging_test")
load("//ledare:internal.bzl", "INTERNAL")
load("//ledare:language_versions.bzl", "PYTHON_VERSION")
load("//ledare:ledare.bzl", "rules_for_tests")
load("//ledare:single_cpu.bzl", "single_cpu_action")
load("//ledare/spec:simulation.bzl", "SIGNOFF_PDK_ATTRS", "SignoffFixtureInfo", "SimulationsInfo", "channel_pool", "electromigration_pool", "pool_readings_arguments", "resolved_readings_action", "signoff_fixture_files", "signoff_pdk_files", "symmetry_pool")

visibility(INTERNAL)

# The check that reads the hot carrier check's own pool of channels
# (`channels` in ledare.bzl's `_POOL_CHECKS`).
_CHANNELS_READER = "hot_carriers"

# Every check that reads the electromigration check's pool, as ledare.bzl's
# `_POOL_CHECKS` names them, in their names' order, of a fixture whose
# readings a test reads of each (readings_test.py holds them to
# pool_readings.py's `READERS`).
POOL_CHECKS = [
    "diode_bias",
    "electromigration",
    "high_voltage_wells",
    "hot_carriers",
    "narrow_poly",
    "poly_currents",
    "preferred_resistor_currents",
    "resistor_currents",
    "voltages",
]

def _signoff_fixture_impl(ctx):
    directory = ctx.label.name + "/"
    outputs = {
        name: ctx.actions.declare_file(directory + name + ".binpb")
        for name in ("circuit", "parameters", "requirements")
    }
    if ctx.attr.symmetry:
        outputs["extracted"] = ctx.actions.declare_file(directory + "extracted.spice")
        outputs["taken_estimates"] = ctx.actions.declare_file(directory + "taken_estimates.binpb")
    elif ctx.attr.magic:
        fail("%s: Magic extracts a symmetry check's fixture's netlist alone" % ctx.label)
    magic = ctx.attr.magic[DefaultInfo].files_to_run if ctx.attr.magic else None
    single_cpu_action(
        ctx,
        runner = ctx.attr.generator[DefaultInfo].files_to_run,
        args = [
            "--module=" + ctx.attr.module,
            "--case=" + ctx.attr.case,
            "--pdk=" + ctx.attr.pdk,
            "--spec-file=" + ctx.file.spec.path,
        ] + (["--magic=" + magic.executable.path] if magic else []) + [
            "--%s=%s" % (name.replace("_", "-"), found.path)
            for name, found in outputs.items()
        ],
        inputs = [ctx.file.spec],
        outputs = outputs.values(),
        tools = [magic] if magic else [],
        mnemonic = "LedareFixtureInputs",
        progress_message = "Writing the fixture %{label}",
        # The symmetry check's fixtures extract their netlists with Magic.
        memory = 1024 if ctx.attr.symmetry else 512,
    )
    return [
        DefaultInfo(files = depset(outputs.values())),
        SignoffFixtureInfo(
            block = ctx.attr.block,
            pdk = ctx.attr.pdk,
            circuit = outputs["circuit"],
            parameters = outputs["parameters"],
            spec = ctx.file.spec,
            requirements = outputs["requirements"],
            extracted = outputs.get("extracted"),
            taken_estimates = outputs.get("taken_estimates"),
        ),
    ]

# A sign-off check's test fixture (`SignoffFixtureInfo`): what its pools are
# planned of, as a block's actions are given it, `<name>/<file>`: the circuit,
# the parameters and the requirements of the case `case` of the generator's
# module `module` on `pdk` (pool_inputs.py), and, of a symmetry check's
# fixture, its extracted netlist and what it takes of Ledare's estimates of a
# mismatch; and its spec of data's hooks, `spec`, which the generator holds
# its case's spec's class to.
_signoff_fixture = rule(
    implementation = _signoff_fixture_impl,
    attrs = {
        # The target that the programs name it by (`--block`).
        "block": attr.string(mandatory = True),
        # The case's name in the module's `POOLS`.
        "case": attr.string(mandatory = True),
        # The package's test-only py_binary of pool_inputs.py, which holds no
        # test's judging code (`no_judging_test`).
        "generator": attr.label(mandatory = True, executable = True, cfg = "exec"),
        # Magic, which a symmetry check's fixture may extract its netlist
        # with (`--magic`).
        "magic": attr.label(executable = True, cfg = "exec"),
        # The module whose `POOLS` holds the case.
        "module": attr.string(mandatory = True),
        "pdk": attr.string(mandatory = True),
        # The spec of data's hooks, a fixture spec's
        # `//ledare/signoff/fixture_specs:<spec>_verification_hooks_spec`.
        "spec": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        # Whether it is a symmetry check's fixture, with an extracted
        # netlist and what it takes of the estimates.
        "symmetry": attr.bool(default = False),
    },
)

def _fixture_readings_impl(ctx):
    fixture = ctx.attr.fixture[SignoffFixtureInfo]
    if not ctx.attr.checks:
        fail("%s: give the checks whose readings to write" % ctx.label)
    if (_CHANNELS_READER in ctx.attr.checks) != bool(ctx.attr.channels):
        fail("%s: the %s check, and it alone, reads the pool of channels, `channels`" % (ctx.label, _CHANNELS_READER))

    # Each check's readings as the readings action writes them, their
    # periods named in their plots, and each held whole, which the tests and
    # the recordings read (`resolved_readings_action`).
    stored = {
        check: ctx.actions.declare_file("%s_stored/%s.binpb" % (ctx.label.name, check))
        for check in ctx.attr.checks
    }
    files = {
        check: ctx.actions.declare_file("%s/%s.binpb" % (ctx.label.name, check))
        for check in ctx.attr.checks
    }
    simulations = ctx.attr.simulations[SimulationsInfo]
    channels = ctx.attr.channels[SimulationsInfo] if ctx.attr.channels else None

    # What the pool was planned of, as its planner was given it, by which
    # the program binds it (`PoolIdentity`), and the pools, as a block's
    # readings' action gives them (`pool_readings_arguments`), of a fixture
    # of no children, at its planning's bound.
    given = pool_readings_arguments(
        fixture.block,
        fixture.pdk,
        signoff_pdk_files(ctx) + signoff_fixture_files(fixture) +
        [("--pool-answers", ctx.file.pool_answers)],
        simulations,
        stored,
        channels = channels,
        extra = struct(
            args = ["--max-conditions=%d" % ctx.attr.max_conditions] if ctx.attr.max_conditions else [],
            files = [],
        ),
    )
    single_cpu_action(
        ctx,
        runner = ctx.attr._runner[DefaultInfo].files_to_run,
        args = given.args,
        inputs = given.inputs,
        outputs = stored.values(),
        mnemonic = "LedarePoolReadings",
        progress_message = "Reading the pool of %{label}",
    )
    for check, found in stored.items():
        resolved_readings_action(
            ctx,
            ctx.attr._resolver[DefaultInfo].files_to_run,
            found,
            files[check],
            simulations,
            channels = channels,
            hot_carriers = check == _CHANNELS_READER,
        )
    return [
        DefaultInfo(files = depset(files.values())),
        OutputGroupInfo(stored = depset(stored.values())),
    ]

# The readings of a fixture's pool, `<name>/<check>.binpb` of each of
# `checks`, by the readings' program that a block's readings' action runs
# (//ledare/signoff:pool_readings_rust), given what its pools were planned of
# and, of the hot carrier check alone, its own pool of channels, at the first
# `max_conditions` of its use's conditions where given, as its pools were
# planned: each period held whole (`resolved_readings_action`), as the
# readings action wrote it before periods named their plots' rows, which
# the tests and the recordings read; as the action writes them,
# `<name>_stored/<check>.binpb`, the output group `stored`.
_fixture_readings = rule(
    implementation = _fixture_readings_impl,
    attrs = dict(SIGNOFF_PDK_ATTRS, **{
        # The hot carrier check's own pool of channels, where it is among
        # `checks`.
        "channels": attr.label(providers = [SimulationsInfo]),
        # The checks whose readings it writes, of `_POOL_CHECKS`.
        "checks": attr.string_list(mandatory = True),
        "fixture": attr.label(mandatory = True, providers = [SignoffFixtureInfo]),
        # The planners' `--max-conditions`, which the program is given too.
        "max_conditions": attr.int(default = 0),
        # The PDK's answers file of the pool's programs.
        "pool_answers": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        # The electromigration check's pool of the fixture.
        "simulations": attr.label(mandatory = True, providers = [SimulationsInfo]),
        "_resolver": attr.label(
            default = "//ledare/signoff:resolved_readings",
            executable = True,
            cfg = "exec",
        ),
        "_runner": attr.label(
            default = "//ledare/signoff:pool_readings_rust",
            executable = True,
            cfg = "exec",
        ),
    }),
)

def _pdk_files(pdk):
    """The PDK's files of the sign-off pools' rules, and its models."""
    return dict(
        descriptor = Label("//ledare/pdk:%s_descriptor_binpb" % pdk),
        stress = rules_for_tests.stress_coefficient_files(pdk),
    )

def _models(pdk):
    return dict(
        models = Label("//ledare/pdk:%s_models" % pdk),
        mismatch_models = Label("//ledare/pdk:%s_mismatch_models" % pdk),
    )

def signoff_fixture_pools(name, generator, module, case, pdk, block, spec, checks, max_conditions = 0):
    """A sign-off fixture's pools and the readings of `checks` of them.

    The fixture, `<name>_inputs` (`_signoff_fixture`); the electromigration
    check's pool of it, `<name>_simulations`, and, where the hot carrier check
    is among `checks`, its pool of channels, `<name>_channel_simulations`,
    each the rule that a block's is (`electromigration_simulations`,
    `channel_simulations`), by the PDK's answers file of the pool's programs;
    and their readings, `<name>`, `<name>/<check>.binpb` of each check. Each
    test-only, `manual`, and private to the package.

    Args:
      name: The readings' name.
      generator: The package's py_binary of pool_inputs.py.
      module: The module whose `POOLS` holds the case.
      case: The case's name there.
      pdk: The process.
      block: The target that the programs name the fixture by.
      spec: The label of the fixture spec's hooks.
      checks: The checks whose readings to write, in order.
      max_conditions: The first that many of the use's conditions, which
        the planners plan and the readings read, every one where 0.
    """
    fixture = name + "_inputs"
    _signoff_fixture(
        name = fixture,
        testonly = True,
        block = block,
        case = case,
        generator = generator,
        module = module,
        pdk = pdk,
        spec = spec,
        tags = ["manual"],
        visibility = ["//visibility:private"],
    )
    answers = Label("//ledare/pdk:%s_pool_answers" % pdk)
    pool = dict(
        testonly = True,
        answers = answers,
        fixture = ":" + fixture,
        max_conditions = max_conditions,
        tags = ["manual"],
        visibility = ["//visibility:private"],
        **dict(_pdk_files(pdk), **_models(pdk))
    )
    electromigration_pool(name = name + "_simulations", **pool)
    channels = None
    if _CHANNELS_READER in checks:
        channels = ":%s_channel_simulations" % name
        channel_pool(name = name + "_channel_simulations", **pool)
    _fixture_readings(
        name = name,
        testonly = True,
        channels = channels,
        checks = checks,
        fixture = ":" + fixture,
        max_conditions = max_conditions,
        pool_answers = answers,
        simulations = ":%s_simulations" % name,
        tags = ["manual"],
        visibility = ["//visibility:private"],
        **_pdk_files(pdk)
    )

def signoff_fixture_symmetry(name, generator, module, case, pdk, block, spec, magic = None):
    """A sign-off fixture's symmetry calibration and its readings.

    The fixture, `<name>_inputs`, with its extracted netlist
    (`_signoff_fixture`); the symmetry check's calibration of it,
    `<name>_simulations`, the rule that a block's is
    (`symmetry_simulations`), of Ledare's estimates of a mismatch on `pdk`;
    and its readings, `<name>`, `<name>.binpb`, by the rule that a block's
    readings are. Each test-only, `manual`, and private to the package.

    Args:
      name: The readings' name.
      generator: The package's py_binary of pool_inputs.py.
      module: The module whose `POOLS` holds the case.
      case: The case's name there.
      pdk: The process.
      block: The target that the programs name the fixture by.
      spec: The label of the fixture spec's hooks.
      magic: Magic, which the generator extracts the netlist with, or None
        where the case writes its netlist itself.
    """
    fixture = name + "_inputs"
    _signoff_fixture(
        name = fixture,
        testonly = True,
        block = block,
        case = case,
        generator = generator,
        magic = magic,
        module = module,
        pdk = pdk,
        spec = spec,
        symmetry = True,
        tags = ["manual"],
        visibility = ["//visibility:private"],
    )
    calibrated = dict(
        testonly = True,
        estimates = rules_for_tests.mismatch_estimate_files(pdk),
        fixture = ":" + fixture,
        tags = ["manual"],
        visibility = ["//visibility:private"],
        **_pdk_files(pdk)
    )
    symmetry_pool(name = name + "_simulations", **dict(calibrated, **_models(pdk)))
    rules_for_tests.symmetry_readings(
        name = name,
        simulations = ":%s_simulations" % name,
        **calibrated
    )

def fixture_spec(spec):
    """The label of a fixture spec's hooks, which a fixture's pools take.

    Args:
      spec: The fixture spec's name in ledare/signoff/fixture_specs.

    Returns:
      The Label of its `<spec>_verification_hooks_spec`.
    """
    return Label("//ledare/signoff/fixture_specs:%s_verification_hooks_spec" % spec)

def signoff_pool_inputs(library, name = "pool_inputs", deps = [], visibility = ["//visibility:private"]):
    """A package's generator of its fixtures' pools' inputs, `<name>`.

    A test-only py_binary of pool_inputs.py (`generator` of
    `signoff_fixture_pools`), and the test that holds it to contain no
    test's judging code, as it is an action's program (decisions/signoff.md,
    "No action's program contains a test's judging code"),
    `<name>_judging_imports_test`.

    Args:
      library: The py_library of the module whose `POOLS` holds the
        package's cases.
      name: The binary's name.
      deps: Further libraries that its cases read, as the PDKs whose
        descriptors they load.
      visibility: The binary's, the packages whose fixtures it writes.
    """
    py_binary(
        name = name,
        testonly = True,
        main_module = "ledare.signoff.pool_inputs",
        python_version = PYTHON_VERSION,
        visibility = visibility,
        deps = [library, Label("//ledare/signoff:pool_inputs")] + deps,
    )
    no_judging_test(
        name = name + "_judging_imports_test",
        size = "small",
        actions = [":" + name],
    )

def signoff_fixture_recordings(name, check, module, block, cases):
    """A pool check's package's simulated fixtures and their recordings.

    Of each case of `cases` on each of its PDKs, its pools and their
    readings of `check`, `<case>_<pdk>_pool` (`signoff_fixture_pools`), of
    what the package's generator, `:pool_inputs` (`signoff_pool_inputs`),
    writes of the case of `module`'s `POOLS`; their recorder,
    `record_readings`, which writes the package's recordings of them, run by
    hand on x86 (record_readings.py), and the recordings test, `<name>`,
    which holds each recording to them (recordings_held.py).

    Args:
      name: The recordings test's name, `<check>_recordings_test`.
      check: The package's check, whose readings are recorded.
      module: The module whose `POOLS` holds the cases.
      block: The target that the programs name the fixtures by.
      cases: Each case by its name: a dict of `pdks`, the PDKs that its
        fixture is written on, `spec`, its fixture spec's name, and
        `max_conditions`, optional, the first that many of its use's
        conditions, every one where 0.
    """
    simulated = []
    data = []
    for case, given in cases.items():
        for pdk in given["pdks"]:
            pool = "%s_%s_pool" % (case, pdk)
            signoff_fixture_pools(
                name = pool,
                generator = ":pool_inputs",
                module = module,
                case = case,
                pdk = pdk,
                block = block,
                spec = fixture_spec(given["spec"]),
                checks = [check],
                max_conditions = given.get("max_conditions", 0),
            )
            simulated.append("--simulated=%s:%s:$(rlocationpath :%s)" % (case, pdk, pool))
            data.append(":" + pool)
    args = ["--package=" + native.package_name(), "--check=" + check] + simulated
    py_binary(
        name = "record_readings",
        testonly = True,
        args = args,
        data = data,
        main_module = "ledare.signoff.record_readings",
        python_version = PYTHON_VERSION,
        tags = ["manual"],
        visibility = ["//visibility:private"],
        deps = [Label("//ledare/signoff:record_readings")],
    )
    py_test(
        name = name,
        # Small: it reads the readings that its pools' targets wrote.
        size = "small",
        args = args,
        data = data + native.glob(["testdata/*.readings.txtpb"]),
        main_module = "ledare.signoff.recordings_held",
        python_version = PYTHON_VERSION,
        deps = [Label("//ledare/signoff:recordings_held")],
    )
