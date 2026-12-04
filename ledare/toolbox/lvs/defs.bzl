# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Configured Magic + netgen LVS tool macro for PDK packages."""

load("//ledare:pdk.bzl", "ledare_layout_tool")

visibility("public")

def netgen_lvs(
        name,
        files = [],
        config = [],
        program = Label("//ledare/toolbox/lvs:lvs_program"),
        reference_netlist_program = Label("//ledare/toolbox/lvs:reference_netlist"),
        tools = None,
        **kwargs):
    """Declares the toolbox Magic + netgen LVS tool (`kind = "lvs"`)."""
    ledare_layout_tool(
        name = name,
        kind = "lvs",
        program = program,
        reference_netlist_program = reference_netlist_program,
        tools = tools if tools != None else {
            "magic": Label("//third_party/magic"),
            "netgen": Label("//tools/netgen"),
        },
        files = files,
        config = config,
        mnemonic = "LedareLvs",
        progress_message = "Comparing the layout of %{label} with its schematic",
        reference_netlist_mnemonic = "LedareReferenceNetlist",
        reference_netlist_progress_message = "Writing the netlist that LVS compares the layout of %{label} with",
        **kwargs
    )
