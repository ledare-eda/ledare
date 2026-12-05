# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Configured DRC tool macro for PDK packages."""

load("//ledare:pdk.bzl", "ledare_check_tool")

visibility("public")

def drc_tool(name, decks, config = [], **kwargs):
    """Declares the toolbox DRC tool (`shape = "drc"`).

    Args:
      name: The tool's target name.
      decks: The `drc_config` target (`//third_party/drc:defs.bzl`) bundling
        the configured decks, output kinds, package-owned decks, and PDK files
        that the DRC runner reads.
      config: Judge-only configuration files (for example the compiled decks
        list), not read by the DRC run itself so that editing them reruns no
        DRC.
      **kwargs: Passed to `ledare_check_tool`.
    """
    ledare_check_tool(
        name = name,
        shape = "drc",
        program = Label("//ledare/toolbox/drc:drc_program"),
        mnemonic = "LedareDrc",
        progress_message = "Checking the layout of %{label} by its PDK's DRC decks",
        adapter = Label("//ledare/toolbox/drc:drc_adapt"),
        adapter_mnemonic = "LedareDrcAdapt",
        adapter_progress_message = "Adapting the DRC report of %{label}",
        reads_cells = True,
        decks = decks,
        config = config,
        **kwargs
    )
