# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test-only helper rule exposing a PDK's sign-off tool's configuration."""

load("//ledare:pdk.bzl", "PdkInfo")

visibility(["//ledare/toolbox/signoff/program:__pkg__"])

def _pdk_signoff_tool_config_impl(ctx):
    pdk_info = ctx.attr.pdk[PdkInfo]
    tools = {}
    for check in pdk_info.checks:
        if check.kind == "tool" and check.tool.shape == "signoff":
            tools[check.tool.label] = check.tool
    if len(tools) != 1:
        fail("%s: PDK %s lists the sign-off program's entries by %d tools, not one: %s" % (
            ctx.label,
            pdk_info.name,
            len(tools),
            ", ".join([str(label) for label in tools]),
        ))
    tool = tools.values()[0]
    config = tool.config.to_list()
    if len(config) != 1:
        fail("%s: the sign-off tool %s has %d configuration files, not one" % (ctx.label, tool.label, len(config)))
    return [DefaultInfo(files = depset(config), runfiles = ctx.runfiles(files = config))]

pdk_signoff_tool_config = rule(
    implementation = _pdk_signoff_tool_config_impl,
    attrs = {
        "pdk": attr.label(mandatory = True, providers = [PdkInfo]),
    },
    doc = "Exposes the one configuration file of the sign-off tool that `pdk[PdkInfo].checks` names, as its runs read it.",
)
