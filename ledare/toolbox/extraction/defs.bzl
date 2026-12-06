# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Configured Magic parasitic extraction tool macro for PDK packages."""

load("//ledare:pdk.bzl", "ledare_layout_tool")

visibility("public")

def magic_extraction(
        name,
        config,
        spice_card_format,
        files = [],
        program = Label("//ledare/toolbox/extraction:extract_program"),
        tools = None,
        **kwargs):
    """Declares the toolbox Magic parasitic extraction tool (`kind = "extraction"`).

    Args:
      name: The tool's target name.
      config: The tool's configuration, a binary
        `ledare.toolbox.extraction.ExtractionConfig`
        (`//ledare/toolbox/extraction:config.proto`), whose paths are relative
        to the PDK's root: the Magic rc file that the extraction starts with.
      spice_card_format: The PDK's compiled cards' facts
        (`<pdk>_spice_card_format.binpb`, `ledare.toolbox.spice.CardFormat`), by
        which the extraction reads Magic's netlist and its passives' sizes:
        the file that the PDK's SPICE simulator, if it has one, takes as
        `spice_card_format`.
      files: The PDK's files that the tool reads, by label, never a copy.
      program: The extraction's program.
      tools: Magic, in place of the toolbox's.
      **kwargs: Passed to `ledare_layout_tool`.
    """
    ledare_layout_tool(
        name = name,
        kind = "extraction",
        program = program,
        tools = tools if tools != None else {
            "magic": Label("//third_party/magic"),
        },
        files = files,
        config = [config],
        spice_card_format = spice_card_format,
        mnemonic = "LedareExtract",
        progress_message = "Extracting the layout of %{label}",
        **kwargs
    )
