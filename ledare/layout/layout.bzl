"""A block's layout on a process, and what checks it: rules that read the
block's LedareBlockInfo.

`name_<pdk>_layout` draws the layout with the block's layout generator from
its parameters on the process, all of which it reads from the block's `name`
(decisions/verification.md, "A block's layout, LVS and extraction are rules
that read its LedareBlockInfo, ..."). The rules that check it, LVS and
extraction, and `name_<pdk>_gds`, which gives its GDS to other packages, read
the layout's LedareLayoutInfo, as do DRC, the sign-off checks, the symmetry,
matching and electromigration checks' report actions and pools, and the spec
checks' (ledare/spec/simulation.bzl, report.bzl, ledare.bzl): the checks that
measure the layout read what this drew rather than drawing it again. So a
block's layout targets can be made in any package, from the block's target
alone, as `ledare_variant` makes a variant's.
"""

load("//ledare:block_info.bzl", "LedareBlockInfo", "check_layout", "check_process")
load("//ledare:listing.bzl", "unsimulated_words")
load("//ledare:single_cpu.bzl", "single_cpu_action")

# Ledare's rules and macros read and make these; blocks use `ledare_block`.
visibility(["//ledare/..."])

LedareLayoutInfo = provider(
    doc = """A block's layout on a process, as `block_layout` draws it, for
the rules that check it.""",
    fields = {
        "block": """The block's label, as LedareBlockInfo's `block`, e.g.
"//blocks/inverter:inverter", by which errors name it.""",
        "cells": """The File of the layout's cells as data, a binary
Library, whose cells report the dummy transistors that they draw: what the
checks that measure the layout read, rather than drawing it again (the
matching test, the spec checks and the planning of their simulations).""",
        "circuit": """The File of the schematic's circuit, a binary Package,
with which extraction names the nets and the golden test recognises the
fingers in the cells.""",
        "drawing": """The File of the golden test's canonical form of the
layout, a binary Drawing (ledare/layout/golden.proto), with what only a
layout being drawn knows: what it drew of each device and its rows'
description.""",
        "gds": """The File of the layout, GDS: as drawn, with the PDK's
own fill and the marks that keep a chip's fill off it
(layout/fill/fill.py).""",
        "pdk": "The process, one of the block's.",
        "spice": """The File of the netlist that LVS compares the layout
with: the schematic's, with the cells' dummies.""",
    },
)

LedareCellsInfo = provider(
    doc = """A block's cells on a process, as its layout action drew them,
which `name_<pdk>_gds` gives the blocks that place it: a parent's layout
action places the child as these cells, never drawing it again
(decisions/layout_library.md, "A placed block's cell is the one that its
own layout drew, given to the parent as data, ...").""",
    fields = {
        "block": "The block's label, as LedareLayoutInfo's `block`.",
        "cells": """The File of the cells, a binary Library, as
LedareLayoutInfo's `cells`.""",
        "pdk": "The process.",
    },
)

LedareExtractionInfo = provider(
    doc = """The netlist extracted from a block's layout, as
`layout_extraction` extracts it, with the layout that it is of.""",
    fields = {
        "extracted": "The File of the extracted netlist.",
        "layout": """The LedareLayoutInfo of the layout that it is
extracted from, against which a check that reads both checks it
(`extracted_netlist`).""",
    },
)

LedareDrcInfo = provider(
    doc = """DRC of a block's layout, as `layout_drc` runs it: a build action,
whose report the DRC test reads.""",
    fields = {
        "files": """The directory of what DRC's action keeps of the decks'
files: KLayout's report of where each violation is, `drc.lyrdb`, where a
KLayout deck ran, the same wherever it ran.""",
        "report": """The File of the DrcReport, binary, written whether or
not the layout passes.""",
    },
)

LedareLvsInfo = provider(
    doc = """LVS of a block's layout, as `layout_lvs` runs it: a build
action, whose report the LVS test and the spec check after layout read.""",
    fields = {
        "netgen_report": "The File of netgen's report.",
        "report": """The File of the LvsReport, binary, written whether or
not the netlists match.""",
    },
)

def layout_process(label, info, layout):
    """The process of `layout`, a LedareLayoutInfo of the block of `info`.

    A rule that reads a block's LedareBlockInfo, `info`, and its layout's,
    as the symmetry test's pool and arguments do, reads the process from the
    layout, and fails, naming its target `label`, if the layout is another
    block's.

    Args:
      label: The rule's label.
      info: The block's LedareBlockInfo.
      layout: The LedareLayoutInfo of a layout of the block.

    Returns:
      The layout's process, one of the block's.
    """
    if layout.block != info.block:
        fail("%s: the layout is %s's, not %s's" % (label, layout.block, info.block))
    return layout.pdk

def extracted_netlist(label, layout, extraction):
    """The netlist of `extraction`, which must be of `layout`.

    A rule that reads a layout's LedareLayoutInfo and its extraction's, as
    the symmetry test's pool and arguments do, gets the extracted netlist
    so, and fails, naming its target `label`, if it was extracted from
    another layout.

    Args:
      label: The rule's label.
      layout: The layout's LedareLayoutInfo.
      extraction: The LedareExtractionInfo of an extraction.

    Returns:
      The File of the extracted netlist.
    """
    if extraction.layout.gds != layout.gds:
        fail("%s: the extraction is of %s, not of the layout %s" % (
            label,
            extraction.layout.gds.short_path,
            layout.gds.short_path,
        ))
    return extraction.extracted

def _block_layout_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    check_process(info, pdk)
    check_layout(info)
    parameters_file = info.parameters_files[pdk]

    # The layout as drawn, which the fill action fills.
    drawn = ctx.actions.declare_file(ctx.outputs.gds.basename.removesuffix(".gds") + "_drawn.gds")
    outputs = [ctx.outputs.gds, ctx.outputs.cells, ctx.outputs.drawing, ctx.outputs.spice, ctx.outputs.circuit]

    # A parent's children, as the cells that their own layout actions drew,
    # which it places rather than drawing them (child_cells.py): each by its
    # field, its target, its schematic generator and its parameters, which
    # find its cells.
    children = []
    child_files = []
    for field, child in info.children.items():
        check_process(child, pdk)
        if pdk not in child.cells:
            fail("%s: its child in `%s`, %s, has no layout on %s, which its layout would place" % (info.block, field, child.block, pdk))
        children += [
            "--child=%s|%s|%s|%s" % (field, child.block, child.generator, child.parameters_files[pdk].path),
            "--child-cells=%s|%s" % (field, child.cells[pdk].path),
        ]
        child_files += [child.parameters_files[pdk], child.cells[pdk]]
    ctx.actions.run(
        executable = info.layout_generator,
        arguments = [
            "--layout=" + info.layout,
            "--parameters-file=" + parameters_file.path,
            "--pdk=" + pdk,
            "--block=" + info.block,
            "--gds=" + drawn.path,
            "--cells=" + ctx.outputs.cells.path,
            "--drawing=" + ctx.outputs.drawing.path,
            "--spice=" + ctx.outputs.spice.path,
            "--circuit=" + ctx.outputs.circuit.path,
        ] + children,
        inputs = [parameters_file] + child_files,
        outputs = [drawn] + outputs[1:],
        # With the PATH that genrules have, in which the tools' wrappers
        # find bash.
        use_default_shell_env = True,
        mnemonic = "LedareLayout",
        progress_message = "Drawing the layout of %{label}",
    )
    klayout = ctx.attr._klayout[DefaultInfo].files_to_run
    magic = ctx.attr._magic[DefaultInfo].files_to_run
    ctx.actions.run(
        executable = ctx.attr._fill[DefaultInfo].files_to_run,
        tools = [klayout, magic],
        arguments = [
            "--drawn=" + drawn.path,
            "--cells=" + ctx.outputs.cells.path,
            "--circuit=" + ctx.outputs.circuit.path,
            "--pdk=" + pdk,
            "--klayout=" + klayout.executable.path,
            "--magic=" + magic.executable.path,
            "--gds=" + ctx.outputs.gds.path,
        ],
        inputs = [drawn, ctx.outputs.cells, ctx.outputs.circuit],
        outputs = [ctx.outputs.gds],
        use_default_shell_env = True,
        mnemonic = "LedareFill",
        progress_message = "Filling the layout of %{label} with its PDK's fill",
    )
    return [
        # In the runfiles of what has it in its `data`, as a genrule's
        # outputs are.
        DefaultInfo(files = depset(outputs), data_runfiles = ctx.runfiles(files = outputs)),
        LedareLayoutInfo(
            block = info.block,
            cells = ctx.outputs.cells,
            circuit = ctx.outputs.circuit,
            drawing = ctx.outputs.drawing,
            gds = ctx.outputs.gds,
            pdk = pdk,
            spice = ctx.outputs.spice,
        ),
    ]

# The layout of `block` on `pdk`, `name_<pdk>_layout`, drawn by the block's
# layout generator from its parameters there (ledare/layout/generate.py),
# all of which it reads from the block's LedareBlockInfo: its GDS, its cells,
# its golden test's Drawing, LVS's netlist and its circuit. A parent's
# layout action is given its children's cells, which their own layout
# actions drew, and places them, never drawing them again: the
# LedareBlockInfo's `children` has them. The GDS is the
# drawn layout filled by a second action with the PDK's own fill, and its
# box marked so that a chip's fill keeps off it
# (layout/fill/fill_layout.py), which every
# check reads. Its outputs are named by the macro that makes it, so that
# other targets name them as files. A layout that can't be drawn or filled
# fails its action, and with it every check that reads the layout.
block_layout = rule(
    implementation = _block_layout_impl,
    attrs = {
        # The block's `name` (`name_library` for an unfinished
        # block, or for one without a spec), whose LedareBlockInfo
        # says what to draw.
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        "cells": attr.output(mandatory = True),
        "circuit": attr.output(mandatory = True),
        "drawing": attr.output(mandatory = True),
        "gds": attr.output(mandatory = True),
        "pdk": attr.string(mandatory = True),
        "spice": attr.output(mandatory = True),
        "_fill": attr.label(default = "//ledare/layout/fill:fill_layout", executable = True, cfg = "exec"),
        "_klayout": attr.label(default = "//tools/klayout:strmrun", executable = True, cfg = "exec"),
        "_magic": attr.label(default = "//tools/magic", executable = True, cfg = "exec"),
    },
)

def _layout_drc_impl(ctx):
    layout = ctx.attr.layout[LedareLayoutInfo]
    report = ctx.outputs.report
    files = ctx.actions.declare_directory(ctx.attr.files)
    single_cpu_action(
        ctx,
        runner = ctx.attr._drc[DefaultInfo].files_to_run,
        args = [
            "drc-report",
            "--gds=" + layout.gds.path,
            "--cells=" + layout.cells.path,
            "--pdk=" + layout.pdk,
            "--report=" + report.path,
            "--files=" + files.path,
        ],
        inputs = [layout.gds, layout.cells],
        outputs = [report, files],
        use_default_shell_env = True,
        mnemonic = "LedareDrc",
        progress_message = "Checking the layout of %{label} by its PDK's DRC decks",
    )
    return [
        DefaultInfo(
            files = depset([report, files]),
            data_runfiles = ctx.runfiles(files = [report, files]),
        ),
        LedareDrcInfo(files = files, report = report),
    ]

# DRC of a layout with the decks that drc configures,
# `name_<pdk>_drc_report` (`drc-report` of ledare/signoff/drc/drc_check.py): a
# build action, which writes its report whether or not the layout passes,
# and fails, with the decks' logs, where a deck does; the DRC test reads the
# report, and so can any other target. On one CPU, as Ledare's actions are,
# KLayout's deck on one thread. Its tools carry the files of the PDKs that
# they read, every PDK's, as LVS's do.
layout_drc = rule(
    implementation = _layout_drc_impl,
    attrs = {
        # The name of the directory of what it keeps of the decks' files, in
        # the package.
        "files": attr.string(mandatory = True),
        # The layout's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        "report": attr.output(mandatory = True),
        "_drc": attr.label(default = "//ledare/signoff/drc:drc", executable = True, cfg = "exec"),
    },
)

def _layout_signoff_impl(ctx):
    layout = ctx.attr.layout[LedareLayoutInfo]
    report = ctx.outputs.report
    single_cpu_action(
        ctx,
        runner = ctx.attr._signoff[DefaultInfo].files_to_run,
        args = [
            "report",
            "--cells=" + layout.cells.path,
            "--circuit=" + layout.circuit.path,
            "--pdk=" + layout.pdk,
            "--report=" + report.path,
        ],
        inputs = [layout.cells, layout.circuit],
        outputs = [report],
        mnemonic = "LedareSignoff",
        progress_message = "Checking the cells of %{label} for what sign-off checks",
    )
    return [DefaultInfo(files = depset([report]), data_runfiles = ctx.runfiles(files = [report]))]

# The sign-off report of a layout, `name_<pdk>_signoff_report` (`report` of
# ledare/signoff/main.py): the checks of the hazards of the PDK's
# catalogue that read the cells and the circuit that the layout action drew,
# the tap distance and the well bias, as a build action, which writes its
# SignoffReport whether or not the layout passes, without what the block
# lists, which the test, `name_<pdk>_signoff`, reads. Its program carries
# every PDK's descriptor, as DRC's carries every PDK's decks.
layout_signoff = rule(
    implementation = _layout_signoff_impl,
    attrs = {
        # The layout's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        "report": attr.output(mandatory = True),
        "_signoff": attr.label(default = "//ledare/signoff:report", executable = True, cfg = "exec"),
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
# (ledare/signoff/lvs/lvs.py): a build action rather than a test, so that the
# spec check after layout can depend on its report. Its tools carry the files
# of the PDKs that they read, every PDK's, so it needs none of its process's.
layout_lvs = rule(
    implementation = _layout_lvs_impl,
    attrs = {
        # The layout's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        "netgen_report": attr.output(mandatory = True),
        "report": attr.output(mandatory = True),
        "_lvs": attr.label(default = "//ledare/signoff/lvs:lvs", executable = True, cfg = "exec"),
        "_magic": attr.label(default = "//tools/magic", executable = True, cfg = "exec"),
        "_netgen": attr.label(default = "//tools/netgen", executable = True, cfg = "exec"),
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
    return [
        DefaultInfo(files = depset([extracted]), data_runfiles = ctx.runfiles(files = [extracted])),
        LedareExtractionInfo(extracted = extracted, layout = layout),
    ]

# The netlist extracted from a layout, with parasitic capacitances and wire
# resistance, and with the schematic's net names, `name_<pdk>_extraction`
# (ledare/layout/extract.py), as LedareExtractionInfo with the layout
# that it is of. It runs at the same time as LVS.
layout_extraction = rule(
    implementation = _layout_extraction_impl,
    attrs = {
        "extracted": attr.output(mandatory = True),
        # The layout's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        "_extract": attr.label(default = "//ledare/layout:extract", executable = True, cfg = "exec"),
        "_magic": attr.label(default = "//tools/magic", executable = True, cfg = "exec"),
    },
)

def _layout_gds_impl(ctx):
    layout = ctx.attr.layout[LedareLayoutInfo]
    if ctx.attr.unfinished:
        fail("%s is unfinished on %s: its BUILD.bazel lists what a foundry or its use rejects, %s, so its layout can't be used until that is fixed" % (
            layout.block,
            layout.pdk,
            ", ".join(ctx.attr.unfinished),
        ))
    if ctx.attr.without_spec:
        fail("%s has no spec, so nothing can judge it, and its layout can't be used until it has one" % layout.block)
    if ctx.attr.unsimulated:
        fail("%s leaves its spec's %s unsimulated, so nothing has judged its statistics, and its layout can't be used until they run" % (
            layout.block,
            unsimulated_words(ctx.attr.unsimulated),
        ))

    # As a filegroup of the GDS has them: the file, and in the runfiles of
    # what has it in its `data`, as the rules above have theirs; and the
    # cells, for the layout actions of the blocks that place it.
    return [
        DefaultInfo(
            files = depset([layout.gds]),
            data_runfiles = ctx.runfiles(files = [layout.gds]),
        ),
        LedareCellsInfo(block = layout.block, cells = layout.cells, pdk = layout.pdk),
    ]

# The layout's GDS for use outside the block's package, `name_<pdk>_gds`,
# whose other layout targets are private, and its cells, LedareCellsInfo,
# which a parent's layout action places. With `unfinished`, what the block
# lists on the process that marks it unfinished, each entry "<check>'s
# <item> (<why>)" (`unfinished` in ledare/listing.bzl), or
# `without_spec`, for a block without a spec, which nothing can judge, or
# `unsimulated`, the kinds of simulation that its spec checks leave out
# (`gradients`, `monte_carlo`), it fails to build, saying why, when
# anything that is built depends on it; tag it "manual" then, so that
# `//...` skips it.
layout_gds = rule(
    implementation = _layout_gds_impl,
    attrs = {
        # The layout's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        "unfinished": attr.string_list(),
        "unsimulated": attr.string_list(),
        "without_spec": attr.bool(),
    },
)
