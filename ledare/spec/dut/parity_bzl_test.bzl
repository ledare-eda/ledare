# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Analysis tests of `block_under_test_parity_test` (`parity.bzl`) and its
`--//ledare/spec/dut:parity_tests` opt-in setting."""

load("@bazel_skylib//lib:unittest.bzl", "analysistest", "asserts")
load("//ledare/spec:simulation.bzl", "RunnerPoolInfo")
load(":parity.bzl", "PARITY_COMPATIBLE", "block_under_test_parity_test")

def _fake_pool_impl(ctx):
    py = ctx.actions.declare_file(ctx.label.name + "/block_under_test.binpb")
    rs = ctx.actions.declare_file(ctx.label.name + "/block_under_test_rust.binpb")
    ctx.actions.write(py, "")
    ctx.actions.write(rs, "")
    return [
        DefaultInfo(files = depset([py])),
        RunnerPoolInfo(
            advances = [],
            block_under_test = py,
            defers_layout = False,
            extracted = py,
            extractions = {},
            first = {},
            first_inputs = {},
            plans = [],
            tests = [],
        ),
        OutputGroupInfo(rust_block_under_test = depset([rs])),
    ]

_fake_pool = rule(
    implementation = _fake_pool_impl,
)

_CompatInfo = provider(
    doc = "Resolved constraint labels of `PARITY_COMPATIBLE`.",
    fields = {"constraints": "List of resolved constraint label strings."},
)

def _compat_probe_impl(ctx):
    return [_CompatInfo(constraints = [str(c.label) for c in ctx.attr.constraints])]

_compat_probe = rule(
    implementation = _compat_probe_impl,
    attrs = {"constraints": attr.label_list()},
)

def _enabled_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    run_env = target[RunEnvironmentInfo].environment
    asserts.equals(env, "1", run_env["LEDARE_WORKERS"])
    asserts.equals(env, "1", run_env["OMP_NUM_THREADS"])
    asserts.true(
        env,
        run_env["PARITY_PYTHON"].endswith("/block_under_test.binpb"),
        "PARITY_PYTHON names block_under_test.binpb: %s" % run_env["PARITY_PYTHON"],
    )
    asserts.true(
        env,
        run_env["PARITY_RUST"].endswith("/block_under_test_rust.binpb"),
        "PARITY_RUST names block_under_test_rust.binpb: %s" % run_env["PARITY_RUST"],
    )
    asserts.true(
        env,
        run_env["PARITY_POOL"].endswith(":parity_bzl_fake_pool"),
        "PARITY_POOL names the pool: %s" % run_env["PARITY_POOL"],
    )
    runfiles = [f.basename for f in target[DefaultInfo].default_runfiles.files.to_list()]
    asserts.true(env, "block_under_test.binpb" in runfiles)
    asserts.true(env, "block_under_test_rust.binpb" in runfiles)
    return analysistest.end(env)

_parity_enabled_test = analysistest.make(
    _enabled_test_impl,
    config_settings = {
        str(Label("//ledare/spec/dut:parity_tests")): True,
    },
)

def _compat_enabled_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    asserts.equals(env, [], target[_CompatInfo].constraints)
    return analysistest.end(env)

_parity_compat_enabled_test = analysistest.make(
    _compat_enabled_test_impl,
    config_settings = {
        str(Label("//ledare/spec/dut:parity_tests")): True,
    },
)

def _compat_disabled_test_impl(ctx):
    env = analysistest.begin(ctx)
    target = analysistest.target_under_test(env)
    asserts.equals(
        env,
        [str(Label("@platforms//:incompatible"))],
        target[_CompatInfo].constraints,
    )
    return analysistest.end(env)

_parity_compat_disabled_test = analysistest.make(
    _compat_disabled_test_impl,
    config_settings = {
        str(Label("//ledare/spec/dut:parity_tests")): False,
    },
)

def parity_bzl_test_suite(name):
    """Analysis tests for `parity.bzl`.

    Args:
      name: Name of the `test_suite` target.
    """
    _fake_pool(
        name = "parity_bzl_fake_pool",
        testonly = True,
        tags = ["manual"],
    )
    block_under_test_parity_test(
        name = "parity_bzl_fixture_test",
        pool = ":parity_bzl_fake_pool",
        tags = ["manual"],
    )
    _compat_probe(
        name = "parity_bzl_compat_probe",
        testonly = True,
        constraints = PARITY_COMPATIBLE,
        tags = ["manual"],
    )
    _parity_enabled_test(
        name = "parity_enabled_analysis_test",
        target_under_test = ":parity_bzl_fixture_test",
    )
    _parity_compat_enabled_test(
        name = "parity_compat_enabled_analysis_test",
        target_under_test = ":parity_bzl_compat_probe",
    )
    _parity_compat_disabled_test(
        name = "parity_compat_disabled_analysis_test",
        target_under_test = ":parity_bzl_compat_probe",
    )
    native.test_suite(
        name = name,
        tests = [
            ":parity_compat_disabled_analysis_test",
            ":parity_compat_enabled_analysis_test",
            ":parity_enabled_analysis_test",
        ],
    )
