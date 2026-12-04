# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That a sweep declares the targets that `sweep_targets` names
(ledare/sweep/sweep_parts.bzl), and their outputs, by which `sweep_problem`
refuses a variant's name that two of a sweep's targets or outputs would have:
every target that the sweep's macro declared in its package, and every file
that they name as an output, and no other, on its process and with or without
its layout, so that an edit of what a variant declares fails here until the
names say it."""

load(":sweep_parts.bzl", "sweep_targets")

visibility(["//framework_tests/...", "//ledare/..."])

# The attributes, by the kind of the rule, whose files of the package a
# sweep's targets name as their outputs (`attr.output` and
# `attr.output_list`), and those whose such files they read: each file that
# a sweep's target names is one or the other, so that an input of the
# package, or another target's output that a sweep's target reads, is never
# counted as the sweep's output, and an attribute of neither, which a change
# to a rule adds, fails the test until it is named here.
_OUTPUT_ATTRIBUTES = {
    "block_layout": ["cells", "circuit", "drawing", "gds", "spice"],
    "genrule": ["outs"],
    "layout_extraction": ["extracted"],
    "layout_lvs": ["netgen_report", "report"],
    "layout_view": ["html", "summary"],
    "_bench_view": ["data", "html", "summary"],
    "_block_proto_binary": ["out"],
    "_block_requirements": ["out"],
    "_info_view": ["html"],
    "_layout_render": ["out"],
    "_schematic_circuit": ["circuit", "images"],
    "_signoff_data": ["data"],
    "_signoff_view": ["html"],
    "_sweep_parameters": ["out"],
    "_verification_view": ["data", "html", "summary"],
}

_INPUT_ATTRIBUTES = {
    "genrule": ["srcs"],
    "py_test": ["data"],
    "spec_simulations": ["extracted", "lvs"],
    "_layout_render": ["gds"],
    "_spec_round": ["extracted", "lvs"],
}

def _targets_impl(ctx):
    run = ctx.actions.declare_file(ctx.label.name + ".sh")
    lines = ["#!/bin/sh", "echo '%s declares %d targets and %d outputs'" % (ctx.attr.sweep, ctx.attr.declared, ctx.attr.outputs)]
    for words, found in [
        ("declares, and sweep_targets does not name", ctx.attr.unexpected),
        ("does not declare, and sweep_targets names", ctx.attr.missing),
        ("has, as sweep_targets names them, twice", ctx.attr.twice),
        ("names a file of the package in an attribute of neither its outputs nor its inputs", ctx.attr.unclassified),
    ]:
        lines.append("echo '%s %s: %s'" % (ctx.attr.sweep, words, ", ".join(found) or "none"))

    # A sweep of no target found would hold nothing.
    held = ctx.attr.declared > 0 and ctx.attr.outputs > 0 and not (ctx.attr.unexpected or ctx.attr.missing or ctx.attr.twice or ctx.attr.unclassified)
    lines.append("exit %d" % (0 if held else 1))
    ctx.actions.write(run, "\n".join(lines) + "\n", is_executable = True)
    return [DefaultInfo(executable = run)]

_targets_test = rule(
    implementation = _targets_impl,
    test = True,
    attrs = {
        "declared": attr.int(mandatory = True),
        "missing": attr.string_list(),
        "outputs": attr.int(mandatory = True),
        "sweep": attr.string(mandatory = True),
        "twice": attr.string_list(),
        "unclassified": attr.string_list(),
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
    keys = {}
    for entry in manifest.get("entries", []):
        label, variant, check = entry.split("|")
        if variant:
            # An entry of a key of the PDK's list is `<variant>+<key>_entry`
            # (`sweep_entry_name`).
            (keys if "+" in label.rpartition(":")[2] else checks)[check] = None
    children = {}
    without = {}
    for found in table.get("children", []):
        variant, field, child = found.split("|")
        children.setdefault(variant, []).append(field)
        if rules["%s_%s_parameters" % (child.rpartition(":")[2], pdk)].get("layoutless"):
            without[field] = None

    # The number of stages that its variants state, and each child's
    # variants, of their `name`s, `_sweep_block`'s `stages`, 0 for
    # Ledare's default.
    stages = rules[sweep + "_" + variants[0]].get("stages") or 1
    child_stages = {}
    for found in table.get("children", []):
        _, field, child = found.split("|")
        child_stages[field] = rules[child.rpartition(":")[2]].get("stages") or 1
    expected = sweep_targets(
        sweep,
        variants,
        pdk,
        list(checks),
        keys = list(keys),
        has_layout = not rules["%s_%s_%s_parameters" % (sweep, variants[0], pdk)].get("layoutless"),
        layout = table.get("layout", True),
        children = children,
        children_without_layout = list(without),
        exceptions = table.get("estimates") != None,
        placements = placements,
        stages = stages,
        child_stages = child_stages,
    )

    # What its macro declared, in this package, as its `generator_name`
    # says, whatever their names; and the files of this package that they
    # name as their outputs, ":<file>", by the attributes of their rules'
    # kinds that are outputs (`_OUTPUT_ATTRIBUTES`), not those that they
    # read (`_INPUT_ATTRIBUTES`), nor the sweep's own exceptions file, a
    # source file, which only `exceptions` names, nor a package of
    # `visibility`, ":__pkg__".
    declared = {
        found["name"]: None
        for found in rules.values()
        if found.get("generator_name") == sweep
    }
    outputs = {}
    unclassified = {}
    for target in declared:
        kind = rules[target]["kind"]
        for attribute, value in rules[target].items():
            if attribute in ("exceptions", "visibility"):
                continue
            files = [
                each[1:]
                for each in (value if type(value) in ("list", "tuple") else [value])
                if type(each) == "string" and each.startswith(":") and each[1:] not in rules
            ]
            if not files or attribute in _INPUT_ATTRIBUTES.get(kind, []):
                continue
            if attribute not in _OUTPUT_ATTRIBUTES.get(kind, []):
                unclassified["%s: %s of %s" % (target, attribute, kind)] = None
                continue
            for each in files:
                outputs[each] = None
    _targets_test(
        name = name,
        size = "small",
        declared = len(declared),
        missing = sorted([found for found in expected.targets if found not in declared] + [found for found in expected.outputs if found not in outputs]),
        outputs = len(outputs),
        sweep = sweep,
        twice = sorted([found for found, whose in expected.names.items() if len(whose) > 1]),
        unclassified = sorted(unclassified),
        unexpected = sorted([found for found in declared if found not in expected.targets] + [found for found in outputs if found not in expected.outputs]),
        visibility = visibility,
    )

sweep_targets_test = macro(
    doc = """A test that the sweep `sweep` of this package declares exactly
the targets and outputs that `sweep_targets` names, no two of one name.""",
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
