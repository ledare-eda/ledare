# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That targets reach no action of a layout: of every target that they
depend on, at any depth, through any attribute, no action whose mnemonic is
a layout's, its fill's, DRC's, LVS's, its extraction's or its sign-off's,
and none of a target of the test's package after layout. A build's
execution log can have no action that isn't reachable so, so this holds
for every build of the targets what a gate would ask of its log. Of a sweep
without layout (`ledare_sweep`'s `layout = False`), its table's targets
(proposals/done/bazel_sweeps.md, step 1); of a block with a layout, its
spec check before layout, which reads none of its layout
(decisions/specs.md, "A spec check before layout reads none of the block's
layout, ...")."""

load(":internal.bzl", "INTERNAL")

visibility(INTERNAL)

_ActionsInfo = provider(
    doc = "The actions of a target and of every target that it depends on.",
    fields = {"actions": "A depset of \"<mnemonic>|<owner's label>\"."},
)

def _actions_impl(target, ctx):
    found = ["%s|%s" % (action.mnemonic, target.label) for action in target.actions]
    transitive = []
    for name in dir(ctx.rule.attr):
        value = getattr(ctx.rule.attr, name)

        # A dict's keys too, as a label-keyed dict's targets are its keys.
        for dependency in (value if type(value) == "list" else list(value.keys()) + list(value.values()) if type(value) == "dict" else [value]):
            if type(dependency) == "Target" and _ActionsInfo in dependency:
                transitive.append(dependency[_ActionsInfo].actions)
    return [_ActionsInfo(actions = depset(found, transitive = transitive))]

_actions = aspect(
    implementation = _actions_impl,
    attr_aspects = ["*"],
)

# The mnemonics of a layout's actions (ledare/layout/layout.bzl), of its
# checks' and of the checks that read its cells, which a look's check's test
# holds the files that its check reads to be made by none of
# (ledare/tests/look_test/look_test.bzl).
LAYOUT_MNEMONICS = [
    "DrcCheck",
    "LedareDrc",
    "LedareDrcAdapt",
    "LedareElectromigrationReport",
    "LedareExtract",
    "LedareFill",
    "LedareGdsView",
    "LedareHighVoltageWellsReport",
    "LedareLayout",
    "LedareLayoutEdit",
    "LedareLayoutView",
    "LedareLvs",
    "LedareMergeDrawingBindings",
    "LedareNarrowPolyReport",
    "LedarePhysicalInterfaceEmit",
    "LedarePhysicalInterfaceValidate",
    "LedarePolyCurrentsReport",
    "LedareReferenceNetlist",
    "LedareScriptLayout",
    "LedareScriptPlan",
    "LedareSignoff",
    "LedareStickDeclarations",
    "LedareStickExpand",
    "LedareStickRows",
]

# What a target of a block's layout, or of a check of it, is named after
# its block and its process (`_layout_targets`, `_layout_checks`).
_LAYOUT_SUFFIXES = [
    "_layout",
    "_gds",
    "_signoff_reports",
    "_lvs_report",
    "_extraction",
    "_postlayout_simulations",
    "_postlayout_report",
    "_symmetry_simulations",
    "_symmetry_readings",
    "_symmetry_report",
    "_matching_report",
]

def _no_layout_actions_impl(ctx):
    found = depset(transitive = [target[_ActionsInfo].actions for target in ctx.attr.targets]).to_list()
    mnemonics = {}
    refused = []
    for entry in found:
        mnemonic, _, owner = entry.partition("|")
        mnemonics[mnemonic] = True
        label = Label(owner)
        if mnemonic in LAYOUT_MNEMONICS or mnemonic in ctx.attr.refused or mnemonic.startswith("LedareSubcells"):
            refused.append(entry)
        elif label.package == ctx.label.package and [suffix for suffix in _LAYOUT_SUFFIXES if label.name.endswith(suffix) and not label.name.endswith("_circuit" + suffix)]:
            refused.append(entry)
    missing = [mnemonic for mnemonic in ctx.attr.expected if mnemonic not in mnemonics]
    run = ctx.actions.declare_file(ctx.label.name + ".sh")
    lines = ["#!/bin/sh"]
    for entry in sorted(refused):
        lines.append("echo 'a layout action: %s'" % entry)
    for mnemonic in missing:
        lines.append("echo 'no %s action'" % mnemonic)
    lines.append("echo '%d actions, of %d mnemonics'" % (len(found), len(mnemonics)))
    lines.append("exit %d" % (1 if refused or missing else 0))
    ctx.actions.write(run, "\n".join(lines) + "\n", is_executable = True)
    return [DefaultInfo(executable = run)]

# A test that `targets` reach no action of a layout, nor one of `refused`'s
# mnemonics, and every one of `expected`'s, which it says it found, decided
# at analysis.
no_layout_actions_test = rule(
    implementation = _no_layout_actions_impl,
    test = True,
    attrs = {
        "expected": attr.string_list(mandatory = True),
        # Mnemonics refused beside a layout's, as `LedareSimulate`, a
        # solve's, where the targets may simulate nothing either.
        "refused": attr.string_list(),
        "targets": attr.label_list(mandatory = True, aspects = [_actions]),
    },
)
