# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Configured Magic + netgen LVS tool macro for PDK packages."""

load("//ledare:pdk.bzl", "ledare_layout_tool")

visibility("public")

def netgen_lvs(
        name,
        config,
        spice_card_format,
        files = [],
        program = Label("//ledare/toolbox/lvs:lvs_program"),
        reference_netlist_program = Label("//ledare/toolbox/lvs:reference_netlist"),
        tools = None,
        **kwargs):
    """Declares the toolbox Magic + netgen LVS tool (`kind = "lvs"`).

    Args:
      name: The tool's target name.
      config: The tool's configuration, a binary
        `ledare.toolbox.lvs.LvsConfig` (`//ledare/toolbox/lvs:config.proto`),
        whose paths are relative to the PDK's root: Magic's rc file and
        netgen's setup Tcl file.
      spice_card_format: The PDK's compiled cards' facts
        (`<pdk>_spice_card_format.binpb`, `ledare.toolbox.spice.CardFormat`), by
        which LVS writes its reference netlist's cards and reads the
        capacitors' sizes: the file that the PDK's SPICE simulator, if it has
        one, takes as `spice_card_format`.
      files: The PDK's files that the tool reads, by label, never a copy.
      program: The LVS comparison program.
      reference_netlist_program: The reference netlist writing program.
      tools: Magic and netgen, in place of the toolbox's.
      **kwargs: Passed to `ledare_layout_tool`.
    """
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
        config = [config],
        spice_card_format = spice_card_format,
        mnemonic = "LedareLvs",
        progress_message = "Comparing the layout of %{label} with its schematic",
        reference_netlist_mnemonic = "LedareReferenceNetlist",
        reference_netlist_progress_message = "Writing the netlist that LVS compares the layout of %{label} with",
        **kwargs
    )
