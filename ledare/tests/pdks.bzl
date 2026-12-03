# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test-only PDK table and helpers for Ledare's own fixtures and tests."""

load("//ledare:pdk.bzl", "PdkInfo")

visibility([
    "//framework_tests/...",
    "//ledare/...",
])

PDKS = {
    "gf180mcuD": "//pdks/gf180mcuD",
    "sky130A": "//pdks/sky130A",
}

def _pdk_guidelines_file_impl(ctx):
    lines = []
    for target in sorted(ctx.attr.pdks, key = lambda t: t[PdkInfo].name):
        info = target[PdkInfo]
        lines.append("pdk|%s" % info.name)
        for check in info.guideline_checks:
            lines.append("check|%s|%s" % (info.name, check))
        for rule_name in info.guideline_matching_rules:
            lines.append("matching|%s|%s" % (info.name, rule_name))
    out = ctx.actions.declare_file(ctx.label.name + ".txt")
    ctx.actions.write(out, "\n".join(lines) + "\n")
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

pdk_guidelines_file = rule(
    implementation = _pdk_guidelines_file_impl,
    attrs = {
        "pdks": attr.label_list(mandatory = True, providers = [PdkInfo]),
    },
    doc = "Writes `PdkInfo.guideline_checks` and `PdkInfo.guideline_matching_rules` for test fixtures.",
)
