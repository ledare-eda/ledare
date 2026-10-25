"""A block's layout on a process, and what checks it: rules that read the
block's LedareBlockInfo.

`name_<pdk>_layout` draws the layout with the block's layout generator from
its parameters on the process, all of which it reads from the block's `name`
(decisions/verification.md, "A block's layout, LVS and extraction are rules
that read its LedareBlockInfo, ..."). The rules that check it, LVS and
extraction, and `name_<pdk>_gds`, which gives its GDS to other packages, read
the layout's LedareLayoutInfo, as the DRC and LVS tests' arguments do
(ledare.bzl). So a block's layout targets can be made in any package, from the
block's target alone, as `ledare_variant` is to make them
(proposals/block_instances.md).
"""

load("//ic/ledare:block_info.bzl", "LedareBlockInfo")

# Ledare's rules and macros read and make these; blocks use `ledare_block`.
visibility(["//ic/ledare/..."])

LedareLayoutInfo = provider(
    doc = """A block's layout on a process, as `block_layout` draws it, for
the rules that check it.""",
    fields = {
        "block": """The block's label, as LedareBlockInfo's `block`, e.g.
"//ic/blocks/inverter:inverter", by which errors name it.""",
        "cells": """The File of the layout's cells as data, a binary
Library, whose cells report the dummy transistors that they draw.""",
        "circuit": """The File of the schematic's circuit, a binary Package,
with which extraction names the nets.""",
        "gds": "The File of the layout, GDS.",
        "pdk": "The process, one of the block's.",
        "spice": """The File of the netlist that LVS compares the layout
with: the schematic's, with the cells' dummies.""",
    },
)

LedareLvsInfo = provider(
    doc = """LVS of a block's layout, as `layout_lvs` runs it: a build
action, whose report the LVS test and the spec test after layout read.""",
    fields = {
        "netgen_report": "The File of netgen's report.",
        "report": """The File of the LvsReport, binary, written whether or
not the netlists match.""",
    },
)

def _block_layout_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    if pdk not in info.processes:
        fail("%s has no parameters on %s, only on %s" % (info.block, pdk, ", ".join(info.processes)))
    if not info.layout:
        fail("%s has no layout generator" % info.block)
    parameters_file = info.parameters_files[pdk]
    outputs = [ctx.outputs.gds, ctx.outputs.cells, ctx.outputs.spice, ctx.outputs.circuit]
    ctx.actions.run(
        executable = info.layout_generator,
        arguments = [
            "--layout=" + info.layout,
            "--parameters-file=" + parameters_file.path,
            "--pdk=" + pdk,
            "--gds=" + ctx.outputs.gds.path,
            "--cells=" + ctx.outputs.cells.path,
            "--spice=" + ctx.outputs.spice.path,
            "--circuit=" + ctx.outputs.circuit.path,
        ],
        inputs = [parameters_file],
        outputs = outputs,
        # With the PATH that genrules have, in which the tools' wrappers
        # find bash.
        use_default_shell_env = True,
        mnemonic = "LedareLayout",
        progress_message = "Drawing the layout of %{label}",
    )
    return [
        # In the runfiles of what has it in its `data`, as a genrule's
        # outputs are.
        DefaultInfo(files = depset(outputs), data_runfiles = ctx.runfiles(files = outputs)),
        LedareLayoutInfo(
            block = info.block,
            cells = ctx.outputs.cells,
            circuit = ctx.outputs.circuit,
            gds = ctx.outputs.gds,
            pdk = pdk,
            spice = ctx.outputs.spice,
        ),
    ]

# The layout of `block` on `pdk`, `name_<pdk>_layout`, drawn by the block's
# layout generator from its parameters there (ic/ledare/layout/generate.py),
# all of which it reads from the block's LedareBlockInfo. Its outputs are
# named by the macro that makes it, so that other targets name them as
# files.
block_layout = rule(
    implementation = _block_layout_impl,
    attrs = {
        # The block's `name` (`name_library` for a known post-layout
        # failure), whose LedareBlockInfo says what to draw.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "cells": attr.output(mandatory = True),
        "circuit": attr.output(mandatory = True),
        "gds": attr.output(mandatory = True),
        "pdk": attr.string(mandatory = True),
        "spice": attr.output(mandatory = True),
    },
)

def _layout_lvs_impl(ctx):
    layout = ctx.attr.layout[LedareLayoutInfo]
    magic = ctx.attr._magic[DefaultInfo].files_to_run
    netgen = ctx.attr._netgen[DefaultInfo].files_to_run
    report = ctx.outputs.report
    netgen_report = ctx.outputs.netgen_report
    ctx.actions.run(
        executable = ctx.attr._lvs[DefaultInfo].files_to_run,
        tools = [magic, netgen],
        arguments = [
            "--gds=" + layout.gds.path,
            "--spice=" + layout.spice.path,
            "--pdk=" + layout.pdk,
            "--magic=" + magic.executable.path,
            "--netgen=" + netgen.executable.path,
            "--report=" + report.path,
            "--netgen_report=" + netgen_report.path,
        ],
        inputs = [layout.gds, layout.spice],
        outputs = [report, netgen_report],
        use_default_shell_env = True,
        mnemonic = "LedareLvs",
        progress_message = "Comparing the layout of %{label} with its schematic",
    )
    return [
        DefaultInfo(
            files = depset([report, netgen_report]),
            data_runfiles = ctx.runfiles(files = [report, netgen_report]),
        ),
        LedareLvsInfo(netgen_report = netgen_report, report = report),
    ]

# LVS of a layout against its schematic, `name_<pdk>_lvs_report`
# (ic/ledare/layout/lvs.py): a build action rather than a test, so that the
# spec test after layout can depend on its report. Its tools carry the files
# of the PDKs that they read, every PDK's, so it needs none of its process's.
layout_lvs = rule(
    implementation = _layout_lvs_impl,
    attrs = {
        # The layout's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        "netgen_report": attr.output(mandatory = True),
        "report": attr.output(mandatory = True),
        "_lvs": attr.label(default = "//ic/ledare/layout:lvs", executable = True, cfg = "exec"),
        "_magic": attr.label(default = "//tools/magic", executable = True, cfg = "exec"),
        "_netgen": attr.label(default = "@eda//:netgen", executable = True, cfg = "exec"),
    },
)

def _layout_extraction_impl(ctx):
    layout = ctx.attr.layout[LedareLayoutInfo]
    magic = ctx.attr._magic[DefaultInfo].files_to_run
    extracted = ctx.outputs.extracted
    ctx.actions.run(
        executable = ctx.attr._extract[DefaultInfo].files_to_run,
        tools = [magic],
        arguments = [
            "--gds=" + layout.gds.path,
            "--cells=" + layout.cells.path,
            "--circuit=" + layout.circuit.path,
            "--pdk=" + layout.pdk,
            "--magic=" + magic.executable.path,
            "--out=" + extracted.path,
        ],
        inputs = [layout.gds, layout.cells, layout.circuit],
        outputs = [extracted],
        use_default_shell_env = True,
        mnemonic = "LedareExtract",
        progress_message = "Extracting the layout of %{label}",
    )
    return [DefaultInfo(files = depset([extracted]), data_runfiles = ctx.runfiles(files = [extracted]))]

# The netlist extracted from a layout, with parasitic capacitances and wire
# resistance, and with the schematic's net names, `name_<pdk>_extraction`
# (ic/ledare/layout/extract.py). It runs at the same time as LVS.
layout_extraction = rule(
    implementation = _layout_extraction_impl,
    attrs = {
        "extracted": attr.output(mandatory = True),
        # The layout's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        "_extract": attr.label(default = "//ic/ledare/layout:extract", executable = True, cfg = "exec"),
        "_magic": attr.label(default = "//tools/magic", executable = True, cfg = "exec"),
    },
)

def _layout_gds_impl(ctx):
    layout = ctx.attr.layout[LedareLayoutInfo]
    if ctx.attr.known_failure:
        fail("%s is known to fail its spec post-layout on %s (%s), so its layout can't be used" % (
            layout.block,
            layout.pdk,
            ctx.attr.known_failure,
        ))

    # As a filegroup of the GDS has them: the file, and in the runfiles of
    # what has it in its `data`, as the rules above have theirs.
    return [DefaultInfo(
        files = depset([layout.gds]),
        data_runfiles = ctx.runfiles(files = [layout.gds]),
    )]

# The layout's GDS for use outside the block's package, `name_<pdk>_gds`,
# whose other layout targets are private. With `known_failure`, the reason
# why the block is known to fail its spec post-layout on the process, it
# fails to build, saying why, when anything that is built depends on it; tag
# it "manual" then, so that `//...` skips it.
layout_gds = rule(
    implementation = _layout_gds_impl,
    attrs = {
        "known_failure": attr.string(),
        # The layout's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
    },
)
