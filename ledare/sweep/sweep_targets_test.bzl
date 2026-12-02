# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That a sweep declares the targets that `sweep_targets` names
(ledare/sweep/sweep_parts.bzl), by which `sweep_problem` refuses a variant's
name that two of a sweep's targets would have: every target that the sweep's
macro declared in its package, and no other, on its process and with or
without its layout, so that an edit of what a variant declares fails here
until the names say it."""

load(":sweep_parts.bzl", "sweep_targets")

visibility(["//framework_tests/...", "//ledare/..."])

def _targets_impl(ctx):
    run = ctx.actions.declare_file(ctx.label.name + ".sh")
    lines = ["#!/bin/sh", "echo '%s declares %d targets'" % (ctx.attr.sweep, ctx.attr.declared)]
    for words, found in [
        ("declares, and sweep_targets does not name", ctx.attr.unexpected),
        ("does not declare, and sweep_targets names", ctx.attr.missing),
        ("has, as sweep_targets names them, twice", ctx.attr.twice),
    ]:
        lines.append("echo '%s %s: %s'" % (ctx.attr.sweep, words, ", ".join(found) or "none"))

    # A sweep of no target found would hold nothing.
    held = ctx.attr.declared > 0 and not (ctx.attr.unexpected or ctx.attr.missing or ctx.attr.twice)
    lines.append("exit %d" % (0 if held else 1))
    ctx.actions.write(run, "\n".join(lines) + "\n", is_executable = True)
    return [DefaultInfo(executable = run)]

_targets_test = rule(
    implementation = _targets_impl,
    test = True,
    attrs = {
        "declared": attr.int(mandatory = True),
        "missing": attr.string_list(),
        "sweep": attr.string(mandatory = True),
        "twice": attr.string_list(),
        "unexpected": attr.string_list(),
    },
)

def _sweep_targets_test_impl(name, visibility, sweep, placements):
    # The sweep's arguments, as its own targets state them, which its macro
    # gave them: its variants and process, of its manifest; the checks of
    # its entries; its child variants, its layout and its own estimates, of
    # its table; and whether a variant or a child has a layout, of its
    # parameters' merge, each an attribute that the rule states only where
    # it is set. A finalizer, which runs after the package's other macros,
    # sees every target that they declared.
    rules = native.existing_rules()
    manifest = rules.get(sweep + "_manifest")
    table = rules.get(sweep + "_all")
    if not manifest or not table:
        fail("%s: no sweep `%s` in this package, whose manifest and table it reads" % (name, sweep))
    variants = list(manifest["variants"])
    pdk = manifest["pdk"]
    checks = {}
    for entry in manifest.get("entries", []):
        _, variant, check = entry.split("|")
        if variant:
            checks[check] = None
    children = {}
    without = {}
    for found in table.get("children", []):
        variant, field, child = found.split("|")
        children.setdefault(variant, []).append(field)
        if rules["%s_%s_parameters" % (child.rpartition(":")[2], pdk)].get("layoutless"):
            without[field] = None
    expected = sweep_targets(
        sweep,
        variants,
        pdk,
        list(checks),
        has_layout = not rules["%s_%s_%s_parameters" % (sweep, variants[0], pdk)].get("layoutless"),
        layout = table.get("layout", True),
        children = children,
        children_without_layout = list(without),
        exceptions = table.get("estimates") != None,
        placements = placements,
    )

    # What its macro declared, in this package, as its `generator_name`
    # says, whatever their names.
    declared = {
        found["name"]: None
        for found in rules.values()
        if found.get("generator_name") == sweep
    }
    _targets_test(
        name = name,
        size = "small",
        declared = len(declared),
        missing = sorted([target for target in expected if target not in declared]),
        sweep = sweep,
        twice = sorted([target for target, whose in expected.items() if len(whose) > 1]),
        unexpected = sorted([target for target in declared if target not in expected]),
        visibility = visibility,
    )

sweep_targets_test = macro(
    doc = """A test that the sweep `sweep` of this package declares exactly
the targets that `sweep_targets` names, no two of one name.""",
    implementation = _sweep_targets_test_impl,
    finalizer = True,
    attrs = {
        "placements": attr.string_list(
            doc = "The parents of `rules_for_tests.sweep`'s `placements`, which the sweep declares beside its variants.",
            configurable = False,
        ),
        "sweep": attr.string(
            doc = "The sweep's name.",
            mandatory = True,
            configurable = False,
        ),
    },
)
