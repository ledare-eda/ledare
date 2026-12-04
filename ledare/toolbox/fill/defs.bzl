# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Configured PDK fill tool macro for PDK packages."""

load("//ledare:pdk.bzl", "ledare_layout_tool")

visibility("public")

def pdk_fill(
        name,
        config,
        files = [],
        program = Label("//ledare/toolbox/fill:fill_program"),
        mirrored_program = Label("//ledare/toolbox/fill:fill_mirrored_program"),
        tools = None,
        **kwargs):
    """Declares the toolbox KLayout + Magic fill tool (`kind = "fill"`).

    Args:
      name: The tool's target name.
      config: The tool's configuration, a binary
        `ledare.toolbox.fill.FillConfig`
        (`//ledare/toolbox/fill:config_proto`), whose generator paths are
        relative to the PDK's root (`PDK_ROOT`).
      files: The PDK's files that the tool reads, by label, never a copy.
      program: The fill executable.
      mirrored_program: The mirrored-fill counting executable.
      tools: External EDA executables (`klayout` and `magic`), in place of the
        toolbox's defaults.
      **kwargs: Passed to `ledare_layout_tool`.
    """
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
        config = [config],
        mnemonic = "LedareFill",
        progress_message = "Filling the layout of %{label} with its PDK's fill",
        mirrored_mnemonic = "LedareFillMirrored",
        mirrored_progress_message = "Counting mirrored-across-middle fill of %{label}",
        **kwargs
    )
