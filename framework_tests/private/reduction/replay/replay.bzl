# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Compare an extracted block or selected children with reduced copies."""

load("@rules_python//python:py_test.bzl", "py_test")
load("@rules_rust//rust:defs.bzl", "rust_binary")
load("//ledare:language_versions.bzl", "PYTHON_VERSION", "RUST_EDITION")
load("//ledare:ledare.bzl", "rules_for_tests")
load("//ledare/spec:report.bzl", "spec_report")
load("//ledare/spec:simulation.bzl", "RunnerPoolInfo", "SimulationsInfo", "spec_pool")
load("//ledare/sweep:sweep.bzl", "ledare_sweep")

visibility(["//framework_tests/private/reduction/array", "//framework_tests/private/reduction/parent", "//scratch/..."])

COMPARE_DEPS = [
    "//ledare/circuit:cards",
    "//ledare/circuit:circuit_py_pb2",
    "//ledare/sim:simulations_py_pb2",
    "//ledare/sim:index_py_pb2",
    "//ledare/spec:measurement_py_pb2",
    "//ledare/spec:spec_report_py_pb2",
    "//third_party/python:protobuf",
    "@rules_python//python/runfiles",
]

def _stage_impl(ctx):
    info = ctx.attr.pool[SimulationsInfo]
    if len(info.simulations) != 1 or len(info.compiled) != 1:
        fail("The sizing comparison expects one simulation stage")
    files = {
        "block": [ctx.attr.pool[RunnerPoolInfo].block_under_test],
        "compiled": info.compiled,
        "stage": info.simulations,
    }[ctx.attr.part]
    return [DefaultInfo(files = depset(files), runfiles = ctx.runfiles(files = files))]

_stage = rule(
    implementation = _stage_impl,
    attrs = {
        "part": attr.string(mandatory = True),
        "pool": attr.label(mandatory = True, providers = [SimulationsInfo, RunnerPoolInfo]),
    },
)

def sizing_test(name, block, pdk, parameters, tests, verification = None):
    """Compare every reading, with independent planning, solving and checks.

    Args:
      name: Test name. Also used as a prefix for the private targets.
      block: A block with a one-stage spec and no internal observations.
      pdk: Process on which to draw the candidate.
      parameters: A single sweep variant's parameter overrides.
      tests: Spec methods to compare, including their test_ prefixes.
      verification: Optional sweep verification override.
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
        verification = verification,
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
    _compare(
        name,
        variant,
        tests,
        prefix + "_postlayout_simulations",
        ":" + reduced,
    )

def reduced_splice(name, fields):
    """Build a private splice tool for replaying an existing combination.

    Use child_test for the paired comparison. This lower-level target lets
    a study replay saved splice inputs without redefining their parent.

    Args:
      name: The executable target.
      fields: Distinct child fields already requested as extracted.
    """
    if not fields or len(depset(fields).to_list()) != len(fields) or any([not field or "," in field for field in fields]):
        fail("Select distinct child fields to reduce")
    runner = "//ledare/spec/dut:splice"
    source = "//framework_tests/private/reduction/replay:child.rs"
    rust_binary(
        name = name,
        srcs = [source],
        crate_root = source,
        data = [runner],
        edition = RUST_EDITION,
        rustc_env = {
            "ORIGINAL_SPLICE": "$(rlocationpath %s)" % runner,
            "RC_FIELDS": ",".join(fields),
        },
        tags = ["manual", "no-typecheck"],
        testonly = True,
        deps = [
            "//framework_tests/private/reduction/replay:trial",
            "//ledare:build_decode_rust",
            "//ledare/sim:driver",
            "//ledare/spec/runner:dut_rust_proto",
            "@crates//:buffa",
            "@rules_rust//rust/runfiles",
        ],
    )

def child_test(name, block, pdk, child_forms, tests):
    """Compare a schematic parent with and without selected child reductions.

    Args:
      name: Name of the paired test and prefix for the research targets.
      block: Parent with a one-stage spec. Probes can read its own nets.
      pdk: Process for both splices.
      child_forms: As on a layoutless variant. Use "reduced" for each
        extracted child to try reducing in the candidate only.
      tests: Spec methods to compare, including their test_ prefixes.
    """
    fields = sorted([k for k, v in child_forms.items() if v == "reduced"])
    if not fields or not tests:
        fail("Select spec tests and at least one child to reduce")
    parent = name + "_parent"

    # This variant exposes just the schematic, parameters and requirements.
    # No extra default spec or sign-off targets for the experiment.
    rules_for_tests.manual_variant(
        name = parent,
        block = block,
        processes = [pdk],
        layout = False,
        child_forms = {
            k: "extracted" if k in fields else v
            for k, v in child_forms.items()
        },
    )

    splice = name + "_splice"
    reduced_splice(name = splice, fields = fields)
    runner = "//ledare/spec/dut:splice"
    source_block = native.package_relative_label(block)
    ref = name + "_full_pool"
    trial = name + "_reduced_pool"
    for pool, program in [(ref, runner), (trial, ":" + splice)]:
        spec_pool(
            name = pool,
            block = ":" + parent,
            base_block_under_test_files = source_block.same_package_label(source_block.name + "_block_under_test_files"),
            circuit = ":" + parent + "_" + pdk + "_schematic_circuit",
            pdk = pdk,
            splice = program,
            stages = 1,
            tags = ["manual"],
            tests = tests,
        )
    _compare(name, ":" + parent, tests, ":" + ref, ":" + trial, fields)

def _compare(name, variant, tests, reference, candidate, fields = []):
    targets = []
    inputs = []
    parts = ["block", "stage", "compiled"] if fields else ["stage", "compiled"]
    for side, pool in [("reference", reference), ("candidate", candidate)]:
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
        for part in parts:
            target = report + "_" + part
            _stage(
                name = target,
                testonly = True,
                part = part,
                pool = pool,
                tags = ["manual"],
            )
            targets.append(":" + target)
            inputs.append(":" + target)

    folder = "//framework_tests/private/reduction/replay:"
    main = folder + ("children.py" if fields else "compare.py")
    extra = ["//ledare/sim/compile:compile_py_pb2", "//ledare/spec/dut:dut_py_pb2"] if fields else []

    # Both tests read files only. Simulations run as separate cached
    # actions. The preflight depends only on the two one-stage plans and
    # indices and can catch a refused input before running the solvers.
    for title, files, options, tail in [
        (name + "_preflight", inputs, ["--preflight"], []),
        (name, targets, [], tests),
    ]:
        py_test(
            name = title,
            size = "small",
            srcs = [folder + "compare.py"] + ([main] if fields else []),
            args = ([",".join(fields)] if fields else []) + options + ["$(rlocationpath %s)" % target for target in files] + tail,
            data = files,
            main = main,
            python_version = PYTHON_VERSION,
            tags = ["manual", "no-typecheck"],
            deps = COMPARE_DEPS + extra,
        )

def sizing_examples(name):
    """Hybrid on a mirror bank and Matched on a switch with two failing readings.

    Args:
      name: Common suffix for the mirror and switch test names.
    """
    sizing_test(
        name = "mirror_" + name,
        block = "//blocks/mirror_bank",
        parameters = {"unit": {
            "l": {"nm": 9200},
            "w": {"nm": 3000},
        }},
        pdk = "sky130A",
        tests = [
            "test_coupling",
            "test_drift",
            "test_gradient",
            "test_matching",
            "test_output_range",
            "test_output_step",
            "test_ratios",
        ],
    )

    sizing_test(
        name = "switch_" + name,
        block = "//blocks/power_switch",
        parameters = {"header": {"w": {"nm": 212500}}},
        pdk = "gf180mcuD",
        tests = [
            "test_drop",
            "test_gate_energy",
            "test_off_current",
        ],
    )
