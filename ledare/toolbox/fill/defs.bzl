# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Configured PDK fill tool macro for PDK packages."""

load("//ledare:pdk.bzl", "ledare_layout_tool")

visibility("public")

def pdk_fill(
        name,
        files = [],
        config = [],
        program = Label("//ledare/toolbox/fill:fill_program"),
        mirrored_program = Label("//ledare/toolbox/fill:fill_mirrored_program"),
        tools = None,
        **kwargs):
    """Declares the toolbox KLayout + Magic fill tool (`kind = "fill"`)."""
    ledare_layout_tool(
        name = name,
        kind = "fill",
        program = program,
        mirrored_program = mirrored_program,
        tools = tools if tools != None else {
            "klayout": Label("//third_party/klayout:strmrun"),
            "magic": Label("//third_party/magic"),
        },
        files = files,
        config = config,
        mnemonic = "LedareFill",
        progress_message = "Filling the layout of %{label} with its PDK's fill",
        mirrored_mnemonic = "LedareFillMirrored",
        mirrored_progress_message = "Counting mirrored-across-middle fill of %{label}",
        **kwargs
    )
