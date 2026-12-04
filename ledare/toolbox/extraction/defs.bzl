# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Configured Magic parasitic extraction tool macro for PDK packages."""

load("//ledare:pdk.bzl", "ledare_layout_tool")

visibility("public")

def magic_extraction(
        name,
        files = [],
        config = [],
        program = Label("//ledare/toolbox/extraction:extract_program"),
        tools = None,
        **kwargs):
    """Declares the toolbox Magic parasitic extraction tool (`kind = "extraction"`)."""
    ledare_layout_tool(
        name = name,
        kind = "extraction",
        program = program,
        tools = tools if tools != None else {
            "magic": Label("//third_party/magic"),
        },
        files = files,
        config = config,
        mnemonic = "LedareExtract",
        progress_message = "Extracting the layout of %{label}",
        **kwargs
    )
