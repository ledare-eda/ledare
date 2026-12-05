# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Declares a PDK's compiled diode bias check configuration (`ledare.DiodeBias`)."""

load("//ledare:pdk_checks.bzl", "PdkCheckConfigInfo")

visibility("public")

def _diode_bias_config_impl(ctx):
    if PdkCheckConfigInfo in ctx.attr.src:
        fail("%s: `diode_bias_config` wraps a compiled `ledare.DiodeBias` file, not %s which already provides `PdkCheckConfigInfo` (hazards %r)" % (
            ctx.label,
            ctx.attr.src.label,
            ctx.attr.src[PdkCheckConfigInfo].hazards,
        ))
    src = ctx.file.src
    return [
        DefaultInfo(files = depset([src]), runfiles = ctx.runfiles(files = [src])),
        PdkCheckConfigInfo(
            estimates = [],
            hazards = ["diode_bias"],
        ),
    ]

diode_bias_config = rule(
    implementation = _diode_bias_config_impl,
    doc = """Wraps a PDK's compiled `ledare.DiodeBias` configuration (`.binpb`) for `diode_bias_tool`.

Forwards `src` unchanged without adding a build action and returns
`PdkCheckConfigInfo(hazards = ["diode_bias"], estimates = [])` so
`ledare_check_tool` and `ledare_pdk` hold the diode-bias check to any
`diode_bias` estimate the PDK declares alongside the `voltages` estimates in
the tool's `voltages_config`.""",
    attrs = {
        "src": attr.label(
            allow_single_file = [".binpb"],
            mandatory = True,
            doc = "The PDK's compiled `ledare.DiodeBias` binary proto, forwarded unchanged.",
        ),
    },
)
