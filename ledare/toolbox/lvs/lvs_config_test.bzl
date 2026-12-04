# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test-only helper rule exposing the LvsConfig file selected by `PdkInfo.lvs`."""

load("//ledare:pdk.bzl", "PdkInfo")

visibility(["//ledare/toolbox/lvs:__pkg__"])

def _pdk_lvs_tool_config_impl(ctx):
    pdk_info = ctx.attr.pdk[PdkInfo]
    lvs_tool = pdk_info.lvs
    if lvs_tool == None:
        fail("%s: PDK %s (%s) names no lvs layout tool" % (ctx.label, pdk_info.name, pdk_info.label))
    config_files = lvs_tool.config.to_list()
    if len(config_files) != 1:
        fail("%s: LVS layout tool %s must declare exactly one config file (got %d)" % (
            ctx.label,
            lvs_tool.label,
            len(config_files),
        ))
    config = config_files[0]
    return [
        DefaultInfo(
            files = depset([config]),
            runfiles = ctx.runfiles(files = [config], transitive_files = lvs_tool.files),
        ),
    ]

pdk_lvs_tool_config = rule(
    implementation = _pdk_lvs_tool_config_impl,
    attrs = {
        "pdk": attr.label(mandatory = True, providers = [PdkInfo]),
    },
    doc = "Exposes the single LvsConfig file selected by `pdk[PdkInfo].lvs.config`, with `lvs.files` in runfiles.",
)
