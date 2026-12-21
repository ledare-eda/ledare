# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Re-run a real sizing candidate's spec on a reduced copy of its DUT."""

load("@rules_python//python:py_test.bzl", "py_test")
load("//ledare:language_versions.bzl", "PYTHON_VERSION")
load("//ledare/spec:report.bzl", "spec_report")
load("//ledare/spec:simulation.bzl", "SimulationsInfo", "spec_pool")
load("//ledare/sweep:sweep.bzl", "ledare_sweep")

visibility(["//framework_tests/private/reduction/...", "//scratch/..."])

def _stage_impl(ctx):
    info = ctx.attr.pool[SimulationsInfo]
    if len(info.simulations) != 1 or len(info.compiled) != 1:
        fail("The sizing comparison expects one simulation stage")
    files = info.compiled if ctx.attr.compiled else info.simulations
    return [DefaultInfo(files = depset(files), runfiles = ctx.runfiles(files = files))]

_stage = rule(
    implementation = _stage_impl,
    attrs = {
        "compiled": attr.bool(),
        "pool": attr.label(mandatory = True, providers = [SimulationsInfo]),
    },
)

def sizing_test(name, block, pdk, parameters, tests):
    """Compare every reading, with independent planning, solving and checks.

    Args:
      name: Test name. Also used as a prefix for the private targets.
      block: A block with a one-stage spec and no internal observations.
      pdk: Process on which to draw the candidate.
      parameters: A single sweep variant's parameter overrides.
      tests: Spec methods to compare, including their test_ prefixes.
    """
    if not tests:
        fail("Select the spec tests to compare")
    sweep = name + "_sweep"
    ledare_sweep(
        name = sweep,
        block = block,
        pdk = pdk,
        tests = tests,
        variants = {"size": json.encode(parameters)},
    )
    variant = ":" + sweep + "_size"
    prefix = variant + "_" + pdk
    reduced = name + "_reduced_pool"
    spec_pool(
        name = reduced,
        stages = 1,
        tags = ["manual"],
        block = variant,
        circuit = prefix + "_schematic_circuit",
        dut = "//framework_tests/private/reduction/replay:sizing",
        extraction = prefix + "_extraction",
        layout = prefix + "_layout",
        lvs = prefix + "_lvs_report.binpb",
        pdk = pdk,
        tests = tests,
    )
    targets = []
    for side, pool in [
        ("reference", prefix + "_postlayout_simulations"),
        ("candidate", ":" + reduced),
    ]:
        report = name + "_" + side
        spec_report(
            name = report,
            testonly = True,
            block = variant,
            simulations = pool,
            shards = 1,
            tags = ["manual"],
        )
        targets.append(":" + report)
        for part in ["stage", "compiled"]:
            target = report + "_" + part
            _stage(
                name = target,
                testonly = True,
                compiled = part == "compiled",
                pool = pool,
                tags = ["manual"],
            )
            targets.append(":" + target)

    # Reading a pair of finished reports is small. The simulations run as
    # their own cached actions with the solver's normal per-session limits.
    py_test(
        name = name,
        size = "small",
        srcs = ["//framework_tests/private/reduction/replay:compare.py"],
        args = ["$(rlocationpath %s)" % target for target in targets] + tests,
        data = targets,
        main = "//framework_tests/private/reduction/replay:compare.py",
        python_version = PYTHON_VERSION,
        tags = ["manual"],
        deps = [
            "//ledare/circuit:circuit_py_pb2",
            "//ledare/sim:simulations_py_pb2",
            "//ledare/sim:index_py_pb2",
            "//ledare/spec:measurement_py_pb2",
            "//ledare/spec:spec_report_py_pb2",
            "//third_party/python:protobuf",
            "@rules_python//python/runfiles",
        ],
    )
