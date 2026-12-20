# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Manual comparisons using a block's first post-layout simulation stage."""

load("@rules_rust//rust:defs.bzl", "rust_test")
load("//ledare:language_versions.bzl", "RUST_EDITION")
load("//ledare/spec:simulation.bzl", "SimulationsInfo")
load("//ledare/tests:pdks.bzl", "pdk_estimate", "pdk_target")

visibility("//framework_tests/private/reduction/...")

def _first_stage_impl(ctx):
    stage = ctx.attr.pool[SimulationsInfo].simulations[0]
    return [DefaultInfo(files = depset([stage]), runfiles = ctx.runfiles(files = [stage]))]

_first_stage = rule(
    implementation = _first_stage_impl,
    attrs = {"pool": attr.label(mandatory = True, providers = [SimulationsInfo])},
)

_PDKS = [
    "gf180mcuD",
    "sky130A",
]

# The PDK inputs to //ledare/spec/runner:solved_testing.
_FILES = {
    "cell-devices": "cell_devices_binpb",
    "descriptor": "descriptor_binpb",
    "facts": "simulator_facts",
    "models": "models",
    "simulation": "simulation_binpb",
    "spice-card-format": "spice_card_format_binpb",
}

_ESTIMATES = {
    "gf180mcuD": [
        pdk_estimate("gf180mcuD", "estimated_diffusion_stress", "coefficients_binpb"),
        pdk_estimate("gf180mcuD", "estimated_resistor_mismatch", "read_binpb"),
    ],
    "sky130A": [],
}

def comparison_test(name, block, size, srcs = None):
    """Run one private solver experiment on each PDK.

    Args:
      name: The test and the default stem of its Rust source.
      block: Block name, optionally prefixed by its package and a colon.
      size: Bazel test size for both PDKs together.
      srcs: Override the source when several tests share one program.
    """
    package, _, target = block.partition(":")
    for pdk in _PDKS:
        _first_stage(
            name = name + "_stage_" + pdk,
            pool = "//blocks/%s:%s_%s_postlayout_simulations" % (package, target or package, pdk),
            tags = ["manual"],
        )
    rust_test(
        name = name,
        size = size,
        srcs = srcs or [name + ".rs"],
        args = [
            "--compile=$(rlocationpath //ledare/toolbox/ngspice/compile:ngspice_compile)",
            "--kernel=$(rlocationpath //ledare/toolbox/ngspice/solver:kernel)",
        ] + [
            "--pdk=" + pdk
            for pdk in _PDKS
        ] + [
            "--stage=%s=$(rlocationpath :%s_stage_%s)" % (pdk, name, pdk)
            for pdk in _PDKS
        ] + [
            "--%s=%s=$(rlocationpath %s)" % (
                key,
                pdk,
                pdk_target(pdk, kind),
            )
            for pdk in _PDKS
            for key, kind in _FILES.items()
        ] + [
            "--estimate=%s=$(rlocationpath %s)" % (pdk, estimate)
            for pdk in _PDKS
            for estimate in _ESTIMATES[pdk]
        ],
        data = [
            "//ledare/toolbox/ngspice/compile:ngspice_compile",
            "//ledare/toolbox/ngspice/solver:kernel",
            "//third_party/ngspice",
        ] + [":" + name + "_stage_" + pdk for pdk in _PDKS] + [
            pdk_target(pdk, kind)
            for pdk in _PDKS
            for kind in _FILES.values()
        ] + [
            estimate
            for pdk in _PDKS
            for estimate in _ESTIMATES[pdk]
        ],
        edition = RUST_EDITION,
        tags = ["manual"],
        use_libtest_harness = False,
        deps = [
            "//framework_tests/private/reduction:experiment_rust",
            "//ledare:build_decode_rust",
            "//ledare/circuit:circuit_rust_proto",
            "//ledare/circuit/reduction:reduction_rust",
            "//ledare/sim:simulations_rust_proto",
            "//ledare/sim/compile:compile_rust_proto",
            "//ledare/sim/waveforms:reader",
            "//ledare/spec/runner:solved_testing",
        ],
    )
