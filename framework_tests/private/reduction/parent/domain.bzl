# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Compare an extracted inverter driving a reduced power switch on a schematic net."""

load("//blocks:pdks.bzl", "PDKS")
load("//framework_tests/private/reduction/replay:replay.bzl", "child_test")
load("//ledare:ledare.bzl", "ledare_block", "ledare_verification")

visibility(["//scratch/..."])

def domain_example(name, pdk = "gf180mcuD"):
    """Build the parent and compare its checks at two child selections.

    Args:
      name: Name of the test and prefix for the research targets.
      pdk: Process for both the inverter and the switch.
    """
    prefix = "//framework_tests/private/reduction/parent:"
    params = "framework_tests.private.reduction.parent.DomainParameters"
    verification = name + "_verification"
    ledare_verification(
        name = verification,
        bench = prefix + "domain.bench",
        spec = prefix + "domain.spec",
        measurements = [
            "//ledare/spec/measurements/library:energy_per_cycle",
            "//ledare/spec/measurements/library:operating_point",
        ],
        parameters_message = params,
        requirements_message = "framework_tests.private.reduction.parent.DomainRequirements",
        deps = [prefix + "domain_proto"],
    )
    block = name + "_domain"
    ledare_block(
        name = block,
        children = {
            "controller": "//blocks/inverter",
            "header": "//blocks/power_switch",
        },
        srcs = [],
        parameters_message = params,
        pdks = PDKS,
        processes = [pdk],
        requirements_files = {pdk: prefix + "domain_reqs.txtpb"},
        schematic = prefix + "domain.schi.star",
        verification = ":" + verification,
        deps = [prefix + "domain_py_pb2", "//ledare/quantity"],
    )
    child_test(
        name = name,
        block = ":" + block,
        pdk = pdk,
        child_forms = {"controller": "extracted", "header": "reduced"},
        tests = ["test_awake", "test_cycle"],
    )
