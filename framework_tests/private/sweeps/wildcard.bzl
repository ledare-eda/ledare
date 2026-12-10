# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That a wildcard runs one test of a sweep's, its check, and draws and
simulates nothing of it: each other of its targets that is a test, as
`tests(:all)` lists them, and its suite of them, are tagged manual, so that
`bazel test //...` runs none of its variants' tests, and its targets that
aren't manual reach no action of a layout nor a solve
(proposals/done/bazel_sweeps.md, "What the macro expands to";
decisions/blocks.md, "A sweep's targets are `testonly`, ...")."""

load("//ledare:layout_actions_test.bzl", "no_layout_actions_test")

visibility("private")

def _tests_manual_impl(ctx):
    run = ctx.actions.declare_file(ctx.label.name + ".sh")
    lines = ["#!/bin/sh", "echo '%s has %d tests and %d suites, every one tagged manual but its check, %s, and: %s'" % (
        ctx.attr.sweep,
        ctx.attr.tests,
        ctx.attr.suites,
        "found" if ctx.attr.check else "missing",
        ", ".join(ctx.attr.unmanual) or "none",
    )]

    # A sweep with no test or no suite found would hold nothing.
    held = ctx.attr.tests > 0 and ctx.attr.suites > 0 and ctx.attr.check and not ctx.attr.unmanual
    lines.append("exit %d" % (0 if held else 1))
    ctx.actions.write(run, "\n".join(lines) + "\n", is_executable = True)
    return [DefaultInfo(executable = run)]

_tests_manual_test = rule(
    implementation = _tests_manual_impl,
    test = True,
    attrs = {
        "check": attr.bool(mandatory = True),
        "suites": attr.int(mandatory = True),
        "sweep": attr.string(mandatory = True),
        "tests": attr.int(mandatory = True),
        "unmanual": attr.string_list(),
    },
)

def _sweep_tests_manual_impl(name, visibility, sweep):
    # The package's targets whose names have the sweep's prefix, as every
    # target of the sweep's has: its variants', made by `ledare_variant`'s
    # implementation, its entries and its check; the package names no other
    # target so but the finalizers' tests, which a finalizer doesn't see. Of
    # them, its tests and its suites: the sweep's own, `name`, which a
    # wildcard would expand into its entries were it not manual. A
    # finalizer, which runs after the package's other macros, sees them all.
    check = sweep + "_check"
    tests = 0
    suites = 0
    unmanual = []
    found_check = False
    wildcard = []
    for found in native.existing_rules().values():
        if found["name"] != sweep and not found["name"].startswith(sweep + "_"):
            continue
        manual = "manual" in found.get("tags", [])
        if not manual:
            wildcard.append(":" + found["name"])
        if found["name"] == check:
            found_check = not manual
            continue
        if found["kind"] == "test_suite":
            suites += 1
        elif found["kind"].endswith("_test"):
            tests += 1
        else:
            continue
        if not manual:
            unmanual.append(found["name"])
    _tests_manual_test(
        name = name,
        size = "small",
        check = found_check,
        suites = suites,
        sweep = sweep,
        tests = tests,
        unmanual = sorted(unmanual),
        visibility = visibility,
    )

    # What a wildcard builds of the sweep, its targets that aren't manual,
    # its check among them, reaches no action of a layout, its checks' or
    # the checks' after it, nor a solve; its check plans the first stage of
    # each variant's spec pool before layout and compiles it.
    no_layout_actions_test(
        name = name + "_actions",
        size = "small",
        expected = [
            "LedareBlockUnderTest",
            "LedareCompile",
            "LedarePlan",
        ],
        refused = ["LedareSimulate"],
        targets = sorted(wildcard),
        visibility = visibility,
    )

sweep_tests_manual_test = macro(
    doc = """A test that every test of the sweep `sweep` in this package but
its check is tagged manual, and that it has some, and `name_actions`, that its
targets that aren't manual draw and simulate nothing.""",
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
