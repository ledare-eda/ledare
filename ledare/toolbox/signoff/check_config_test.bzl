# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test-only helper rule exposing a check tool's configuration file selected by `PdkInfo.checks`."""

load("//ledare:pdk.bzl", "PdkInfo")

visibility(["//ledare/toolbox/signoff/..."])

def _pdk_check_tool_config_impl(ctx):
    pdk_info = ctx.attr.pdk[PdkInfo]
    matched = [entry for entry in pdk_info.checks if entry.key == ctx.attr.check]
    if not matched:
        fail("%s: PDK %s (%s) declares no check %r" % (
            ctx.label,
            pdk_info.name,
            pdk_info.label,
            ctx.attr.check,
        ))
    entry = matched[0]
    if entry.kind != "tool" or entry.tool == None:
        fail("%s: PDK %s check %r has kind %r, not \"tool\"" % (
            ctx.label,
            pdk_info.name,
            ctx.attr.check,
            entry.kind,
        ))
    config_files = entry.tool.config.to_list()
    if len(config_files) != ctx.attr.expected_count:
        fail("%s: PDK %s check %r tool %s must declare %d config file(s) (got %d)" % (
            ctx.label,
            pdk_info.name,
            ctx.attr.check,
            entry.tool.label,
            ctx.attr.expected_count,
            len(config_files),
        ))
    chosen = config_files[ctx.attr.index]
    return [
        DefaultInfo(
            files = depset([chosen]),
            runfiles = ctx.runfiles(files = [chosen]),
        ),
    ]

pdk_check_tool_config = rule(
    implementation = _pdk_check_tool_config_impl,
    attrs = {
        "check": attr.string(mandatory = True),
        "expected_count": attr.int(default = 1),
        "index": attr.int(default = 0),
        "pdk": attr.label(mandatory = True, providers = [PdkInfo]),
    },
    doc = "Exposes one configuration file selected by `pdk[PdkInfo].checks[check].tool.config[index]`.",
)
