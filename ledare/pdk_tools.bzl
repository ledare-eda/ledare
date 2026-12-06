# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Framework rule and provider for a PDK's layout tools.

A PDK declares its layout tools (`extraction`, `lvs`, and `fill`) with
`ledare_layout_tool` (or through the toolbox macros in
`//ledare/toolbox/{extraction,lvs,fill}:defs.bzl`) and attaches them to
`ledare_pdk(extraction = ..., lvs = ..., fill = ...)`.

Re-exported from `//ledare:pdk.bzl` so a PDK package needs one framework `load`.
"""

visibility("public")

# Characters that break a single-line field in action metadata or diagnostics.
_LINE_BREAKS = {
    "\n": "a line feed",
    "\013": "a line tabulation",
    "\014": "a form feed",
    "\r": "a carriage return",
    "\034": "a file separator",
    "\035": "a group separator",
    "\036": "a record separator",
    "\302\205": "a next line (U+0085)",
    "\342\200\250": "a line separator (U+2028)",
    "\342\200\251": "a paragraph separator (U+2029)",
}

LAYOUT_TOOL_KINDS = ["extraction", "lvs", "fill"]

_REQUIRED_TOOLS = {
    "extraction": ("magic",),
    "fill": ("klayout", "magic"),
    "lvs": ("magic", "netgen"),
}

# The kinds whose program reads its tool's configuration, one file, which a
# tool of the kind must give: extraction's
# (`//ledare/toolbox/extraction:config.proto`), LVS's
# (`//ledare/toolbox/lvs:config.proto`), and fill's
# (`//ledare/toolbox/fill:config.proto`).
_CONFIGURED = ["extraction", "lvs", "fill"]

# The kinds whose programs read the PDK's cards' facts, the netlists' unit
# of length among them (`ledare.toolbox.spice.CardFormat`,
# ledare/toolbox/spice/card_format.proto), which a SPICE simulator shares:
# the extraction reads Magic's netlist and its passives' sizes by them, and
# LVS reads the capacitors' sizes and writes the reference netlist by them
# (decisions/pdks_and_tools.md, "The cards' facts that extraction, LVS and a
# SPICE simulator share are a toolbox configuration of their own"). A tool
# takes the file itself, so that a PDK that runs no simulation still
# extracts and checks its layouts.
_READS_SPICE_CARD_FORMAT = ["extraction", "lvs"]

PdkLayoutToolInfo = provider(
    doc = "A configured layout tool (`extraction`, `lvs`, or `fill`) returned by `ledare_layout_tool`.",
    fields = {
        "config": "Depset of configuration Files carried by this tool: exactly one, the tool's configuration, which its actions pass as `--config`.",
        "files": "Depset of PDK Files that this tool reads.",
        "kind": "Closed layout tool kind: one of `\"extraction\"`, `\"lvs\"`, or `\"fill\"`.",
        "label": "Canonical Label of the `ledare_layout_tool` target.",
        "mirrored_mnemonic": "Bazel action mnemonic for the mirrored fill action (`kind == \"fill\"`), or empty string.",
        "mirrored_program": "DefaultInfo.files_to_run of the mirrored fill executable (`kind == \"fill\"`), or None.",
        "mirrored_progress_message": "Bazel progress message for the mirrored fill action (`kind == \"fill\"`), or empty string.",
        "mnemonic": "Bazel action mnemonic for this tool's primary action.",
        "program": "DefaultInfo.files_to_run of this tool's primary executable.",
        "progress_message": "Bazel progress message for this tool's primary action, or empty string.",
        "reference_netlist_mnemonic": "Bazel action mnemonic for the reference netlist action (`kind == \"lvs\"`), or empty string.",
        "reference_netlist_program": "DefaultInfo.files_to_run of the reference netlist executable (`kind == \"lvs\"`), or None.",
        "reference_netlist_progress_message": "Bazel progress message for the reference netlist action (`kind == \"lvs\"`), or empty string.",
        "spice_card_format": "The PDK's compiled cards' facts, a `ledare.toolbox.spice.CardFormat` `.binpb` File, whose cards and netlists' unit of length this tool's programs read (`kind == \"extraction\"` or `\"lvs\"`), which its actions pass as `--spice-card-format`; None for `fill`.",
        "tools": "Dict from external EDA tool name (such as `\"magic\"`, `\"netgen\"`, or `\"klayout\"`) to DefaultInfo.files_to_run in exec configuration.",
    },
)

def _line_break(text):
    for ch, name in _LINE_BREAKS.items():
        if ch in text:
            return name
    return None

def _check_text(label, attr_name, value, allow_empty = False):
    if not value:
        if allow_empty:
            return value
        fail("%s: %s must not be empty" % (label, attr_name))
    if value != value.strip():
        fail("%s: %s must not have leading or trailing whitespace, got %r" % (label, attr_name, value))
    brk = _line_break(value)
    if brk != None:
        fail("%s: %s must be a single line (contains %s)" % (label, attr_name, brk))
    return value

def _ledare_layout_tool_impl(ctx):
    if ctx.attr.exec_compatible_with:
        fail(
            ("%s: `exec_compatible_with` is not supported on `ledare_layout_tool` (got %s): " +
             "a layout tool's executables are exec-configured for this target's execution platform " +
             "while layout actions run on the layout target's; leave `exec_compatible_with` unset") % (
                ctx.label,
                ", ".join([str(t.label) for t in ctx.attr.exec_compatible_with]),
            ),
        )
    kind = ctx.attr.kind
    mnemonic = _check_text(ctx.label, "mnemonic", ctx.attr.mnemonic)
    progress_message = _check_text(ctx.label, "progress_message", ctx.attr.progress_message, allow_empty = True)
    mirrored_mnemonic = _check_text(ctx.label, "mirrored_mnemonic", ctx.attr.mirrored_mnemonic, allow_empty = True)
    mirrored_progress_message = _check_text(
        ctx.label,
        "mirrored_progress_message",
        ctx.attr.mirrored_progress_message,
        allow_empty = True,
    )
    reference_netlist_mnemonic = _check_text(
        ctx.label,
        "reference_netlist_mnemonic",
        ctx.attr.reference_netlist_mnemonic,
        allow_empty = True,
    )
    reference_netlist_progress_message = _check_text(
        ctx.label,
        "reference_netlist_progress_message",
        ctx.attr.reference_netlist_progress_message,
        allow_empty = True,
    )

    if kind == "fill":
        if ctx.attr.mirrored_program == None:
            fail("%s: kind \"fill\" requires `mirrored_program`" % ctx.label)
        if not mirrored_mnemonic:
            fail("%s: kind \"fill\" requires `mirrored_mnemonic`" % ctx.label)
    elif ctx.attr.mirrored_program != None or mirrored_mnemonic or mirrored_progress_message:
        fail("%s: kind %r cannot set `mirrored_program`, `mirrored_mnemonic`, or `mirrored_progress_message`" % (
            ctx.label,
            kind,
        ))

    if kind == "lvs":
        if ctx.attr.reference_netlist_program == None:
            fail("%s: kind \"lvs\" requires `reference_netlist_program`" % ctx.label)
        if not reference_netlist_mnemonic:
            fail("%s: kind \"lvs\" requires `reference_netlist_mnemonic`" % ctx.label)
    elif ctx.attr.reference_netlist_program != None or reference_netlist_mnemonic or reference_netlist_progress_message:
        fail("%s: kind %r cannot set `reference_netlist_program`, `reference_netlist_mnemonic`, or `reference_netlist_progress_message`" % (
            ctx.label,
            kind,
        ))

    tools = {}
    for key, target in sorted(ctx.attr.tools.items()):
        _check_text(ctx.label, "tools key", key)
        ftr = target[DefaultInfo].files_to_run
        if ftr == None or ftr.executable == None:
            fail("%s: tools[%r] (%s) must be an executable target" % (ctx.label, key, target.label))
        tools[key] = ftr

    required_tools = _REQUIRED_TOOLS[kind]
    missing = [name for name in required_tools if name not in tools]
    if missing:
        fail("%s: kind %r requires tools %s (missing: %s)" % (
            ctx.label,
            kind,
            ", ".join(required_tools),
            ", ".join(missing),
        ))
    extra = [name for name in tools if name not in required_tools]
    if extra:
        fail("%s: kind %r accepts only tools %s (unexpected: %s)" % (
            ctx.label,
            kind,
            ", ".join(required_tools),
            ", ".join(extra),
        ))

    # Every layout tool kind reads its configuration, one file, which its
    # programs are given as `--config`.
    if kind in _CONFIGURED and len(ctx.files.config) != 1:
        fail("%s: kind %r requires exactly one `config` file, its configuration (got %d)" % (
            ctx.label,
            kind,
            len(ctx.files.config),
        ))

    spice_card_format = ctx.file.spice_card_format
    if kind in _READS_SPICE_CARD_FORMAT and spice_card_format == None:
        fail(("%s: kind %r requires `spice_card_format`, the PDK's compiled cards' facts " +
              "(`<pdk>_spice_card_format.binpb`), whose cards and unit of length its programs read") % (
            ctx.label,
            kind,
        ))
    if kind not in _READS_SPICE_CARD_FORMAT and spice_card_format != None:
        fail("%s: kind %r cannot set `spice_card_format`, which only `extraction` and `lvs` read" % (
            ctx.label,
            kind,
        ))

    return [
        DefaultInfo(files = depset(ctx.files.files + ctx.files.config)),
        PdkLayoutToolInfo(
            config = depset(ctx.files.config),
            files = depset(ctx.files.files),
            kind = kind,
            label = ctx.label,
            mirrored_mnemonic = mirrored_mnemonic,
            mirrored_program = ctx.attr.mirrored_program[DefaultInfo].files_to_run if ctx.attr.mirrored_program != None else None,
            mirrored_progress_message = mirrored_progress_message,
            mnemonic = mnemonic,
            program = ctx.attr.program[DefaultInfo].files_to_run,
            progress_message = progress_message,
            reference_netlist_mnemonic = reference_netlist_mnemonic,
            reference_netlist_program = ctx.attr.reference_netlist_program[DefaultInfo].files_to_run if ctx.attr.reference_netlist_program != None else None,
            reference_netlist_progress_message = reference_netlist_progress_message,
            spice_card_format = spice_card_format,
            tools = tools,
        ),
    ]

ledare_layout_tool = rule(
    implementation = _ledare_layout_tool_impl,
    doc = """Declares a configured layout tool returning `PdkLayoutToolInfo`.

The interface is closed by `kind` (`extraction`, `lvs`, or `fill`), carrying the
tool's executable (`program`, plus `mirrored_program` for `fill` and
`reference_netlist_program` for `lvs`), external EDA tool executables (`tools`,
in exec configuration), PDK files (`files`), tool configuration (`config`), the
PDK's cards' facts that `extraction` and `lvs` read (`spice_card_format`), and action
metadata.
""",
    attrs = {
        "config": attr.label_list(
            allow_files = True,
            doc = "Tool-specific configuration files: for `extraction`, exactly one binary `ledare.toolbox.extraction.ExtractionConfig`, for `lvs`, exactly one binary `ledare.toolbox.lvs.LvsConfig`, and for `fill`, exactly one binary `ledare.toolbox.fill.FillConfig`, each with paths relative to the PDK's root.",
        ),
        "files": attr.label_list(
            allow_files = True,
            doc = "PDK files read by this layout tool (such as Magic/netgen setup or fill generator scripts).",
        ),
        "kind": attr.string(
            mandatory = True,
            values = LAYOUT_TOOL_KINDS,
            doc = "Closed layout tool kind: `extraction`, `lvs`, or `fill`.",
        ),
        "mirrored_mnemonic": attr.string(
            doc = "Bazel action mnemonic for the mirrored fill action (`kind = \"fill\"` only, required for `fill`).",
        ),
        "mirrored_program": attr.label(
            executable = True,
            cfg = "exec",
            doc = "Mirrored-fill counting executable (`kind = \"fill\"` only, required for `fill`).",
        ),
        "mirrored_progress_message": attr.string(
            doc = "Bazel progress message for the mirrored fill action (`kind = \"fill\"` only).",
        ),
        "mnemonic": attr.string(
            mandatory = True,
            doc = "Bazel action mnemonic for this tool's primary action.",
        ),
        "program": attr.label(
            mandatory = True,
            executable = True,
            cfg = "exec",
            doc = "Primary executable for this layout tool.",
        ),
        "progress_message": attr.string(
            doc = "Bazel progress message for this tool's primary action.",
        ),
        "reference_netlist_mnemonic": attr.string(
            doc = "Bazel action mnemonic for the reference netlist action (`kind = \"lvs\"` only, required for `lvs`).",
        ),
        "reference_netlist_program": attr.label(
            executable = True,
            cfg = "exec",
            doc = "Reference netlist writing executable (`kind = \"lvs\"` only, required for `lvs`).",
        ),
        "reference_netlist_progress_message": attr.string(
            doc = "Bazel progress message for the reference netlist action (`kind = \"lvs\"` only).",
        ),
        "spice_card_format": attr.label(
            allow_single_file = [".binpb"],
            doc = "The PDK's compiled cards' facts (`<pdk>_spice_card_format.binpb`, a `ledare.toolbox.spice.CardFormat`), how its devices are written as SPICE cards and the netlists' unit of length, which the programs of `extraction` and `lvs` read: required for those kinds, refused for `fill`. A PDK with a SPICE simulator passes the file that its simulator takes as `spice_card_format`.",
        ),
        "tools": attr.string_keyed_label_dict(
            cfg = "exec",
            doc = "External EDA tool executables required by this kind (`magic` for `extraction`; `magic` and `netgen` for `lvs`; `klayout` and `magic` for `fill`), each in exec configuration.",
        ),
    },
)

def validate_pdk_layout_tool(ctx, attr_name, target, expected_kind):
    """Extracts and validates an optional `PdkLayoutToolInfo` on `ledare_pdk`.

    Args:
      ctx: Rule context of `ledare_pdk`.
      attr_name: Attribute name on `ledare_pdk` (`extraction`, `lvs`, or `fill`).
      target: Attribute value (`Target` or `None`).
      expected_kind: Expected `PdkLayoutToolInfo.kind`.

    Returns:
      The `PdkLayoutToolInfo` provider, or `None` when `target` is `None`.
    """
    if target == None:
        return None
    tool = target[PdkLayoutToolInfo]
    if tool.kind != expected_kind:
        fail("%s: `%s` (%s) has kind %r, expected %r" % (
            ctx.label,
            attr_name,
            target.label,
            tool.kind,
            expected_kind,
        ))
    return tool
