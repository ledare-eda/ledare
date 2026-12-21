# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""An eight-bit AC and spec replay using a fresh array layout."""

load("//framework_tests/private/reduction:comparison.bzl", "comparison_test")
load("//framework_tests/private/reduction/replay:replay.bzl", "sizing_test")
load("//ledare:ledare.bzl", "ledare_verification")

visibility(["//scratch/..."])

# Change only the number of bits and the matching list of single vias.
# Each character is a bottom plate with a track in that row. The first
# entry is row zero, the lowest row. d is the dummy.
_ROWS = ["4567d", "24567", "14567", "3567", "2567", "34567", "4567", "067", "4567", "34567", "2567", "3567", "14567", "24567", "4567"]

def plates_example(name):
    """Declare the paired report test and the AC experiment.

    Args:
      name: Name of the report test. The AC experiment adds _ac.
    """
    prefix = "//framework_tests/private/reduction/array:"
    verification = name + "_weighing"
    ledare_verification(
        name = verification,
        bench = prefix + "plates.bench",
        measurements = ["//blocks/cdac:capacitor_weights"],
        parameters_message = "blocks.cdac.CdacParameters",
        requirements_message = "blocks.cdac.CdacRequirements",
        spec = "//blocks/cdac:cdac.spec",
        deps = ["//blocks/cdac:cdac_proto"],
    )

    sizing_test(
        name = name,
        block = "//blocks/cdac",
        pdk = "sky130A",
        tests = ["test_linearity", "test_mismatch"],
        parameters = {
            "bits": 8,
            "single_cuts": [{
                "at": [
                    "row%d.%s.drop" % (i, n)
                    for i in range(len(_ROWS) - 1, -1, -1)
                    for n in ["shield.upper"] + ["b" + j for j in _ROWS[i].elems()] + ["shield.lower"]
                ] + ["shield.top.drop"],
                "nets": ["b%d" % i for i in range(8)] + ["bd", "vss"],
                "why": "One cut where the landing pads cross tracks at minimum pitch.",
            }],
        },
        verification = ":" + verification,
    )

    # Two networks at four frequencies and ten drives each. Medium,
    # 53 s in the first loaded run on 2026-12-21.
    comparison_test(
        name = name + "_ac",
        size = "medium",
        crate_root = prefix + "plates_test.rs",
        srcs = [prefix + "plates_test.rs", prefix + "ac.rs"],
        pools = {"sky130A": ":" + name + "_sweep_size_sky130A_postlayout_simulations"},
        extra_deps = [prefix + "array_model", "//ledare/pdk:pdk_rust_proto", "//ledare/circuit:cards_rust"],
    )
