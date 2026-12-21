# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Which widths clear the power switch's drop limit on fresh layouts?"""

load("@rules_python//python:py_test.bzl", "py_test")
load("//ledare:language_versions.bzl", "PYTHON_VERSION")
load(":replay.bzl", "COMPARE_DEPS", "sizing_test")

visibility(["//scratch/..."])

def width_cases(name):
    """Compare every width, the ranking and the first passing size per PDK.

    Args:
      name: The test suite and the prefix of its tests.
    """
    checks = []
    reports = []
    args = []
    for pdk, start, fingers in [("gf180mcuD", 4360, 50), ("sky130A", 4200, 120)]:
        for i in range(17):
            case = name + "_" + pdk[0] + ("0" + str(i))[-2:]
            width = (start + 10 * i) * fingers
            sizing_test(
                name = case,
                block = "//blocks/power_switch",
                pdk = pdk,
                parameters = {"header": {"w": {"nm": width}}},
                tests = ["test_drop", "test_off_current", "test_gate_energy", "test_area"],
            )
            checks.append(":" + case)
            args.extend([pdk, str(width)])
            for suffix in ["_reference", "_candidate", "_sweep_size_" + pdk + "_report"]:
                report = ":" + case + suffix
                reports.append(report)
                args.append("$(rlocationpath %s)" % report)

    # Read 102 reports. The simulations run in the pools' cached actions.
    folder = "//framework_tests/private/reduction/replay:"
    py_test(
        name = name + "_choice",
        size = "small",
        srcs = [folder + "compare.py", folder + "widths.py"],
        args = args,
        data = reports,
        main = folder + "widths.py",
        python_version = PYTHON_VERSION,
        tags = ["manual", "no-typecheck"],
        deps = COMPARE_DEPS,
    )
    native.test_suite(
        name = name,
        tags = ["manual"],
        tests = checks + [":" + name + "_choice"],
    )
