# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That no test of a sweep's is one that a wildcard runs: each of its targets
that is a test, as `tests(:all)` lists them, is tagged manual, so that
`bazel test //...` runs none of its variants' tests (proposals/
bazel_sweeps.md, "What the macro expands to")."""

visibility("private")

def _tests_manual_impl(ctx):
    run = ctx.actions.declare_file(ctx.label.name + ".sh")
    lines = ["#!/bin/sh", "echo '%s has %d tests, every one tagged manual but: %s'" % (
        ctx.attr.sweep,
        ctx.attr.tests,
        ", ".join(ctx.attr.unmanual) or "none",
    )]

    # A sweep with no test found would hold nothing.
    held = ctx.attr.tests > 0 and not ctx.attr.unmanual
    lines.append("exit %d" % (0 if held else 1))
    ctx.actions.write(run, "\n".join(lines) + "\n", is_executable = True)
    return [DefaultInfo(executable = run)]

_tests_manual_test = rule(
    implementation = _tests_manual_impl,
    test = True,
    attrs = {
        "sweep": attr.string(mandatory = True),
        "tests": attr.int(mandatory = True),
        "unmanual": attr.string_list(),
    },
)

def _sweep_tests_manual_impl(name, visibility, sweep):
    # The package's tests whose names have the sweep's prefix, as every
    # target of the sweep's has: its variants', made by `ledare_variant`'s
    # implementation, and its entries; the package names no other target
    # so. A finalizer, which runs after the package's other macros, sees
    # them all.
    tests = 0
    unmanual = []
    for found in native.existing_rules().values():
        if not found["name"].startswith(sweep + "_") or not found["kind"].endswith("_test"):
            continue
        tests += 1
        if "manual" not in found.get("tags", []):
            unmanual.append(found["name"])
    _tests_manual_test(
        name = name,
        size = "small",
        sweep = sweep,
        tests = tests,
        unmanual = sorted(unmanual),
        visibility = visibility,
    )

sweep_tests_manual_test = macro(
    doc = """A test that every test of the sweep `sweep` in this package is
tagged manual, and that it has some.""",
    implementation = _sweep_tests_manual_impl,
    finalizer = True,
    attrs = {
        "sweep": attr.string(
            doc = "The sweep's name.",
            mandatory = True,
            configurable = False,
        ),
    },
)
