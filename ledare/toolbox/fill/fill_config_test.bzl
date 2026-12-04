# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test-only helper rule exposing the FillConfig file selected by `PdkInfo.fill`."""

load("//ledare:pdk.bzl", "PdkInfo")

visibility(["//ledare/toolbox/fill:__pkg__"])

def _pdk_fill_tool_config_impl(ctx):
    pdk_info = ctx.attr.pdk[PdkInfo]
    fill_tool = pdk_info.fill
    if fill_tool == None:
        fail("%s: PDK %s (%s) names no fill layout tool" % (ctx.label, pdk_info.name, pdk_info.label))
    config_files = fill_tool.config.to_list()
    if len(config_files) != 1:
        fail("%s: fill layout tool %s must declare exactly one config file (got %d)" % (
            ctx.label,
            fill_tool.label,
            len(config_files),
        ))
    config = config_files[0]
    return [
        DefaultInfo(
            files = depset([config]),
            runfiles = ctx.runfiles(files = [config], transitive_files = fill_tool.files),
        ),
    ]

pdk_fill_tool_config = rule(
    implementation = _pdk_fill_tool_config_impl,
    attrs = {
        "pdk": attr.label(mandatory = True, providers = [PdkInfo]),
    },
    doc = "Exposes the single FillConfig file selected by `pdk[PdkInfo].fill.config`, with `fill.files` in runfiles.",
)
