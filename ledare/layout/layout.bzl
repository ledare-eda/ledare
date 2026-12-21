# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block's layout on a process, and what checks it: rules that read the
block's LedareBlockInfo.

`name_<pdk>_layout` draws the layout from the block's stick diagram or its
procedural layout at its parameters on the process, all of which it reads
from the block's `name`
(decisions/signoff.md, "A block's layout, LVS and extraction are rules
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
load("//ledare:pdk_checks.bzl", "PdkCheckToolInfo")
load("//ledare:runfiles.bzl", "rlocationpath")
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
        "drawing_bindings": """The File of private drawing-to-shape provenance
emitted during drawing (`name_<pdk>_drawing_bindings.binpb`), a binary
DrawingBindings (ledare/layout/physical_interface.proto), consumed by
interface emission and inspection without ever entering PhysicalInterface.""",
        "drawn_circuit": """The File of the drawn circuit, a binary Package,
with the cells' dummies and each MIM capacitor that its cell turns a
quarter with its width and length swapped (layout/devices/turned.rs), from
which `layout_lvs` writes LVS's reference netlist.""",
        "fill_mirrored": """The File of fill polygon counts when the layout's
fill is mirrored across its middle row against across its axis alone, a binary
FillMirrored (ledare/layout/fill/fill_mirrored.proto), which the sign-off
report lists; None of a layout that no fill action wrote.""",
        "fill_removed": """The File of what the fill left out of each
placement of a block's fill under its placers' metal, a binary FillRemoved
(ledare/layout/fill/fill_removed.proto), which the sign-off report lists;
None of a layout that no fill action wrote.""",
        "gds": """The File of the layout, GDS: as drawn, with the PDK's
own fill and the marks that keep a chip's fill off it
(toolbox/fill/fill.rs).""",
        "interface_candidate": """The File of the candidate PhysicalInterface
emitted by `LedarePhysicalInterfaceEmit` (`name_<pdk>_interface_candidate.binpb`),
available for inspection even when validation fails.""",
        "interface_identity": """The File of the producer-generated
ExpectedInterfaceIdentity (`name_<pdk>_interface_identity.binpb`) written by
`LedarePhysicalInterfaceValidate` alongside `physical_interface`, or None for a
legacy layout without checked physical interface declarations.""",
        "interface_report": """The File of the InterfaceReport emitted by
`LedarePhysicalInterfaceEmit` (`name_<pdk>_interface_report.binpb`), written
even when interface checks fail.""",
        "label": """The canonical repository-qualified Label of this block or
variant, as `LedareBlockInfo.label`.""",
        "pdk": "The process, one of the block's.",
        "pdk_info": "The `PdkInfo` provider of the layout's process.",
        "physical_interface": """The File of the validated published
PhysicalInterface (`name_<pdk>_physical_interface.binpb`), written by the
separate `LedarePhysicalInterfaceValidate` gate action only on success, or None
for a legacy layout without checked physical interface declarations.""",
    },
)

LedareLayoutViewInfo = provider(
    doc = """The routing/stick artifacts of a block's layout, for `layout_view`
(`name_<pdk>_view` and `name_<pdk>_gds_view`). Present on every
`block_layout`.""",
    fields = {
        "block": "The block's label, as LedareLayoutInfo's `block`.",
        "cells": "The File of the layout's cells (`cells.binpb`).",
        "child_interfaces": "Dict mapping each direct checked child's field name to its published PhysicalInterface File.",
        "circuit": "The File of the schematic's circuit (`circuit.binpb`).",
        "declarations": "The File of the rows' Declarations, or None.",
        "drawn": "The File of the lowering's Drawn message, or None.",
        "expanded": "The File of the stick/script Expanded message, or None.",
        "gds": "The File of the filled GDS.",
        "interface_candidate": "The File of the unvalidated candidate PhysicalInterface, or None.",
        "interface_identity": "The File of the producer-generated ExpectedInterfaceIdentity, or None.",
        "interface_report": "The File of the InterfaceReport (written even on check failure), or None.",
        "lowered_rows": "The File of the lowered Rows message, or None.",
        "pdk": "The process.",
        "physical_interface": "The File of the validated published PhysicalInterface, or None.",
        "rows": "The File of the initial placed Rows message, or None.",
        "rows_statements": "The File of the rows' Statements, or None.",
        "source": "The derived `.stk` source directory or `.stk.star` File, or None.",
    },
)

LedareCellsInfo = provider(
    doc = """A block's cells and published physical interface on a process, as
its layout action drew and validated them, which `name_<pdk>_gds` gives the
blocks that place it: a parent's layout action places the child as these cells,
never drawing it again (decisions/layout_library.md, "A placed block's cell is
the one that its own layout drew, given to the parent as data, ...").""",
    fields = {
        "block": "The block's label, as LedareLayoutInfo's `block`.",
        "cells": """The File of the cells, a binary Library, as
LedareLayoutInfo's `cells`.""",
        "interface_identity": """The File of the producer-generated
ExpectedInterfaceIdentity, as LedareLayoutInfo's `interface_identity`, or None
for a legacy layout without checked physical interface declarations.""",
        "label": "The canonical repository-qualified Label of this block or variant.",
        "pdk": "The process.",
        "physical_interface": """The File of the published PhysicalInterface,
as LedareLayoutInfo's `physical_interface`, or None for a legacy layout without
checked physical interface declarations.""",
    },
)

LedareCircuitInfo = provider(
    doc = """A block's circuit on a process from its schematic alone, as
`name_<pdk>_schematic_circuit` writes it, which the checks of a sweep that
has no layout (a block without one, or a variant with `layout = False`) read in the place of
LedareLayoutInfo's `circuit`: the circuit's sign-off (a run of `signoff_reports` of a circuit) and
the electromigration check's pool, its readings and the checks beside it
that read no cells (proposals/done/bazel_sweeps.md, the lead's decision 11).
Its fields are LedareLayoutInfo's of the same names, so that what reads a
layout's block, process and circuit (`layout_process`, `signoff_block_files`)
reads them alike.""",
    fields = {
        "bindings": "The File of the span-free SchematicBindings proto (`name_<pdk>_bindings.binpb`), or None.",
        "block": "The block's label, as LedareBlockInfo's `block`.",
        "circuit": "The File of the schematic's circuit, a binary Package.",
        "declarations": "The File of the schematic's Declarations proto (name_<pdk>_declarations.binpb).",
        "pdk": "The process.",
        "pdk_info": "The `PdkInfo` provider of the circuit's process.",
    },
)

LedareExtractionInfo = provider(
    doc = """The netlist extracted from a block's layout, as
`layout_extraction` extracts it, with the layout that it is of.""",
    fields = {
        "extraction": """The File of the extraction's typed result, a binary
`ledare.Extraction` (ledare/circuit/extraction.proto), which a block of it
holds the cards of (ledare/layout/extracted.py); the extraction writes no SPICE
text.""",
        "layout": """The LedareLayoutInfo of the layout that it is
extracted from, against which a check that reads both checks it
(`extraction_result`).""",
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
    doc = """LVS of a block's layout, as `layout_lvs` runs it: two build
actions, writing the reference netlist and comparing the layout with it,
whose report the LVS test and the spec check after layout read.""",
    fields = {
        "netgen_report": "The File of netgen's report.",
        "report": """The File of the LvsReport, binary, written whether or
not the netlists match.""",
        "spice": """The File of the reference netlist that LVS compares the
layout with: the schematic's, with the cells' dummies and turned MIM
capacitors, written from the layout's drawn circuit.""",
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

def extraction_result(label, layout, extraction):
    """The typed result of `extraction`, which must be of `layout`.

    A rule that reads a layout's LedareLayoutInfo and its extraction's, as
    the symmetry test's pool and readings and the spec check after layout
    do, gets the extraction's typed result so, and fails, naming its target
    `label`, if it was extracted from another layout.

    Args:
      label: The rule's label.
      layout: The layout's LedareLayoutInfo.
      extraction: The LedareExtractionInfo of an extraction.

    Returns:
      The File of the extraction's typed result, a binary `ledare.Extraction`
      (ledare/circuit/extraction.proto).
    """
    if extraction.layout.gds != layout.gds:
        fail("%s: the extraction is of %s, not of the layout %s" % (
            label,
            extraction.layout.gds.short_path,
            layout.gds.short_path,
        ))
    return extraction.extraction

def _single(target, suffix):
    """The one file of `target` whose name ends with `suffix`."""
    found = [f for f in target[DefaultInfo].files.to_list() if f.basename.endswith(suffix)]
    if len(found) != 1:
        fail("%s has no single file ending %s" % (target.label, suffix))
    return found[0]

def _schematic_bindings(ctx):
    """The span-free SchematicBindings File of `ctx.attr.schematic_circuit`, or None."""
    if ctx.attr.schematic_circuit and LedareCircuitInfo in ctx.attr.schematic_circuit:
        return ctx.attr.schematic_circuit[LedareCircuitInfo].bindings
    return None

def _children_cells(info, pdk):
    """The cells and published physical interfaces of a parent's children on `pdk`.

    Each as the child's own layout action drew and validated it, which the
    parent's layout places rather than drawing the child again
    (ledare/layout/child_cells.py).

    Args:
      info: The parent's LedareBlockInfo.
      pdk: The process.

    Returns:
      A list of `(field, child, cells, physical_interface)`, each child's
      field, its LedareBlockInfo, the File of its cells on `pdk` (a binary
      Library), the optional File of its published PhysicalInterface on `pdk`,
      and the optional File of its producer-generated ExpectedInterfaceIdentity
      on `pdk`; failing, naming the child, where one has no layout there or its
      cells, physical_interfaces, and interface_identities PDK maps disagree.
    """
    found = []
    for field, placed in info.children.items():
        child = placed.info
        check_process(child, pdk)
        interfaces = placed.physical_interfaces
        identities = placed.interface_identities
        cell_keys = sorted(placed.cells.keys())
        if cell_keys != sorted(interfaces.keys()) or cell_keys != sorted(identities.keys()):
            fail("%s: its child in `%s`, %s, has mismatched PDK keys (cells=%r, physical_interfaces=%r, interface_identities=%r)" % (
                info.block,
                field,
                child.block,
                cell_keys,
                sorted(interfaces.keys()),
                sorted(identities.keys()),
            ))
        if pdk not in placed.cells:
            fail("%s: its child in `%s`, %s, has no layout on %s, which its layout would place" % (info.block, field, child.block, pdk))
        iface = interfaces[pdk]
        ident = identities[pdk]
        if (iface == None) != (ident == None):
            fail("%s: its child in `%s`, %s, on %s must provide both physical_interface and interface_identity or neither" % (
                info.block,
                field,
                child.block,
                pdk,
            ))
        found.append((field, child, placed.cells[pdk], iface, ident))
    return found

def _child_binding_inputs(children):
    """Builds child cell/binding CLI flags and input File lists for placement and drawing.

    Legacy children pass `--child-binding=legacy|<field>|<target_label>`;
    checked children pass
    `--child-binding=checked|<field>|<interface>|<expected_identity>|<target_label>`.
    Keeping `target_label` last lets diagnostic labels contain `|` unambiguously.
    """
    cells = [c for _, _, c, _, _ in children]
    child_files = list(cells)
    binding_flags = []
    for field, child, _, iface, ident in children:
        if iface != None:
            child_files.append(iface)
            child_files.append(ident)
            binding_flags.append("--child-binding=checked|%s|%s|%s|%s" % (field, iface.path, ident.path, str(child.label)))
        else:
            binding_flags.append("--child-binding=legacy|%s|%s" % (field, str(child.label)))
    draw_flags = [
        # Each child's target, which errors name, and its cells.
        "--child-cells=%s|%s" % (child.block, c.path)
        for _, child, c, _, _ in children
    ] + binding_flags
    return cells, child_files, binding_flags, draw_flags

def _subcells_of(directory, level):
    """The files of each subcell of `level` in `directory`, by its def.

    `directory` is the front end's directory of the subcells, as a
    `map_directory` template sees it, whose files stand at
    `level_<level>/<def>/<file>` (ledare/layout/stick/expansion/
    stick_declarations.rs), or a script's plan's, at the name of each
    call's cut, `level_<level>/slice(1)/<file>` (procedural_layouts.md,
    "Subcells"), which holds no `/`, `|` or `%`; a level that no subcell
    reaches has none.

    Args:
      directory: The template's input directory.
      level: The level, from 1.

    Returns:
      A dict from each def's name to a dict from each of its files' names to
      the File.
    """
    found = {}
    lead = directory.directory.path + "/level_%d/" % level
    for file in directory.children:
        if not file.path.startswith(lead):
            continue
        name, _, rest = file.path[len(lead):].partition("/")
        found.setdefault(name, {})[rest] = file
    return found

def _cells_of(directory):
    """The cells and optional checked interfaces of each subcell in `directory`.

    `directory` is a level's `cells`, as a `map_directory` template sees it,
    and holds each def's `<def>/cells.binpb` and `<def>/interface.binpb`.

    Args:
      directory: The template's input directory, or None for the level
        below the deepest, which draws nothing.

    Returns:
      A pair `(cells, interfaces)`, each a dict from a def's name to its File.
    """
    if directory == None:
        return {}, {}
    cells = {}
    interfaces = {}
    lead = directory.directory.path + "/"
    for file in directory.children:
        name, _, rest = file.path[len(lead):].partition("/")
        if rest == "cells.binpb":
            cells[name] = file
        elif rest == "interface.binpb":
            interfaces[name] = file
    return cells, interfaces

def _subcells_level(template_ctx, *, input_directories, output_directories, tools, additional_inputs, additional_params):
    """The chain of each subcell of a level, a `map_directory` template's.

    Bazel calls it once the front end, or a script's host's plan, has
    written its directory, and the level below has drawn its cells, at
    execution (decisions/routing.md, "A block's stick diagram is drawn by a
    chain of build actions, ..." and "A diagram's subcells are drawn by
    chains of their own, ..."). For each subcell of the level, it chains the
    steps that the block takes, each an action on the subcell's own files,
    which the front end or the plan wrote in `level_<k>/<def>/`, on the
    variant's, and on the parts and the cells of the subcells that it
    calls, each step's outputs at `<def>/` in the level's directories, a
    name of each def's and step's own. Of a diagram's subcell
    (`_diagram_subcell`): its rows placed, of its part (`place_rows
    --part`), in `work`; its expansion on them (`stick_steps expand
    --part`), in `work`; and its drawing by the drawing program
    (ledare/layout/draw, `draw --part`), its cells in `cells`, its Drawing in `drawings` and what its lowering chose
    in `choices`, as text (`--choices`), which no placer reads. Of a
    script's (`_script_subcell`): the host's run of its function, given its
    part (`script_layout --part`), which writes what the diagram's first
    three steps write, in `work`; and the same drawing in its script mode
    (`draw --script --part`), its cells and its Drawing, as a
    script's drawing writes no choices. Its callees stand at the level
    below, each named by an empty `call.<callee>`, as the template sees
    file names and not their contents: each is given to the steps that read
    it, a `--callee` each, its part (`level_<k+1>/<callee>/part.binpb`) to
    every step and the cells that its own drawing drew, of the level below's
    `cells`, to each step but a diagram's expansion, so that each subcell's
    steps read their callees' files and no other subcell's. The front end
    and the plan write the tree whole, so a callee that isn't there, or one
    of the deepest level, which calls none, is a fault of Ledare's.

    Args:
      template_ctx: The template's context.
      input_directories: The front end's or the plan's directory,
        `subcells`, and, but at the deepest level, the level below's cells,
        `below`.
      output_directories: The level's `work`, `cells`, `drawings` and
        `lines`, and a diagram's `choices`.
      tools: Stick's programs, the rows' step and the drawing program, or
        the host and the drawing program, by name.
      additional_inputs: The variant's files and the children's cells.
      additional_params: The level, `level`, and the arguments that every
        step takes of the variant, `chain`, as json.encode gives a struct
        of them (`_stick_actions`, `_script_actions`), whose `script` says
        which chain it is.
    """
    level = additional_params["level"]
    chain = json.decode(additional_params["chain"])
    below = _subcells_of(input_directories["subcells"], level + 1)
    below_cells, below_interfaces = _cells_of(input_directories.get("below"))
    lines = []
    for name, files in sorted(_subcells_of(input_directories["subcells"], level).items()):
        callees = sorted([f.removeprefix("call.") for f in files if f.startswith("call.")])
        missing = [c for c in callees if c not in below or c not in below_cells or c not in below_interfaces]
        if missing:
            # The front end and the plan write each callee at the level
            # below its caller's, and refuse a call deeper than the block's
            # depth.
            fail("the subcell %s of level %d calls %s, but no level of the build below it holds them" % (name, level, ", ".join(missing)))
        subcell = struct(
            name = name,
            files = files,
            part = files["part.binpb"],
            callees = callees,
            parts = [below[c]["part.binpb"] for c in callees],
            cells = [below_cells[c] for c in callees],
            interfaces = [below_interfaces[c] for c in callees],
        )
        if chain["script"]:
            drawn = _script_subcell(template_ctx, subcell, chain, output_directories, tools, additional_inputs)
        else:
            drawn = _diagram_subcell(template_ctx, subcell, chain, output_directories, tools, additional_inputs)
        lines.append((name, drawn))

    # Each subcell's drawing's line and its outputs, after every subcell's
    # steps, in a directory of the level's that only a test of a drawer's
    # lines reads (`_written_line`): so that a
    # step's place among the expanded actions, by which Bazel keys it, is
    # the same as before the lines were written, as a server that expanded
    # the level without them would otherwise mistake one action for another.
    for name, drawn in lines:
        _written_line(template_ctx, tools, output_directories["lines"], name, drawn)

def _called(subcell):
    """A `--callee` for each subcell that `subcell` calls.

    Each its part, its cells, and its optional checked interface file, as the
    steps that place their cells take them.

    Args:
      subcell: The subcell, as `_subcells_level` gives it.

    Returns:
      The arguments.
    """
    return [
        "--callee=%s|%s|%s" % (p.path, c.path, i.path)
        for p, c, i in zip(subcell.parts, subcell.cells, subcell.interfaces)
    ]

def _diagram_subcell(template_ctx, subcell, chain, output_directories, tools, additional_inputs):
    """The rows, the expansion and the drawing of a diagram's subcell.

    As `_subcells_level` chains them, each an action on the subcell's own
    files, the variant's and its callees'.

    Args:
      template_ctx: The template's context.
      subcell: The subcell: its `name`, its `files` by name, its `part`,
        and its callees' `parts` and `cells`.
      chain: The arguments that every step takes of the variant.
      output_directories: The level's directories.
      tools: Stick's programs and the rows' step, by name.
      additional_inputs: The variant's files and the children's cells.

    Returns:
      The drawing's command line, from its step on, `arguments`, and the
      words of it that name its outputs, `outputs`, which the level writes
      (`_written_line`).
    """
    name = subcell.name
    program = tools["stick_steps"]
    expand = tools["stick_expand"]
    variant = additional_inputs["variant"]
    children = additional_inputs["children"]
    parts = subcell.parts
    cells_of_callees = subcell.cells
    interfaces_of_callees = subcell.interfaces
    called = _called(subcell)
    source = subcell.files["source.stk"]
    declarations = subcell.files["declarations.binpb"]
    statements = subcell.files["rows_statements.binpb"]
    part = subcell.part
    common = chain["common"] + ["--diagram=" + source.path, "--part=" + part.path]
    draw_common = chain["draw_common"] + ["--diagram=" + source.path, "--part=" + part.path]
    rows = template_ctx.declare_file(name + "/rows.binpb", directory = output_directories["work"])
    template_ctx.run(
        executable = tools["place_rows"],
        inputs = depset([declarations, statements, part] + parts + cells_of_callees + interfaces_of_callees, transitive = [variant, children]),
        outputs = [rows],
        arguments = chain["rows"] + [
            # The block's diagram, named, never read: its name is in what
            # a refusal says, beside the declarations' sources, which name
            # the subcell and a line of its derived source.
            "--diagram=" + chain["diagram"],
            "--declarations=" + declarations.path,
            "--statements=" + statements.path,
            "--part=" + part.path,
            "--output=" + rows.path,
        ] + called,
        progress_message = "Placing the rows of the subcell %s of %%{label}" % name,
    )
    expanded = template_ctx.declare_file(name + "/expanded.binpb", directory = output_directories["work"])
    text = template_ctx.declare_file(name + "/expanded.txt", directory = output_directories["work"])
    template_ctx.run(
        executable = program,
        tools = [expand],
        # Its callees' parts, whose pins its rows of cells take as their
        # contacts; not their cells, which the placed rows carry.
        inputs = depset([source, rows, part] + parts, transitive = [variant]),
        outputs = [expanded, text],
        arguments = ["expand"] + common + [
            "--stick-expand=" + expand.executable.path,
            "--rows=" + rows.path,
            "--output=" + expanded.path,
            "--text=" + text.path,
        ] + ["--callee=" + p.path for p in parts],
        progress_message = "Expanding the subcell %s of %%{label} on its rows" % name,
    )
    cells = template_ctx.declare_file(name + "/cells.binpb", directory = output_directories["cells"])
    interface = template_ctx.declare_file(name + "/interface.binpb", directory = output_directories["cells"])
    drawing = template_ctx.declare_file(name + "/drawing.binpb", directory = output_directories["drawings"])

    # A directory of its own, which no step reads, as the block's
    # drawing reads level 1's `cells`: so that what a subcell chose
    # changes no input of the block's.
    choices = template_ctx.declare_file(name + "/choices.txtpb", directory = output_directories["choices"])
    drawing_bindings = template_ctx.declare_file(name + "/drawing_bindings.binpb", directory = output_directories["bindings"])
    arguments = ["draw"] + draw_common + chain["children"] + [
        "--declarations=" + declarations.path,
        "--statements=" + statements.path,
        "--rows=" + rows.path,
        "--expanded=" + expanded.path,
        "--cells=" + cells.path,
        "--subcell-interface-out=" + interface.path,
        "--drawing=" + drawing.path,
        "--choices=" + choices.path,
        "--drawing-bindings=" + drawing_bindings.path,
    ] + called
    template_ctx.run(
        executable = tools["draw"],
        inputs = depset([source, declarations, statements, rows, expanded, part] + parts + cells_of_callees + interfaces_of_callees, transitive = [variant, children]),
        outputs = [cells, interface, drawing, choices, drawing_bindings],
        arguments = arguments,
        progress_message = "Drawing the subcell %s of %%{label} from its stick diagram" % name,
    )
    return struct(
        arguments = arguments,
        outputs = ["--cells=" + cells.path, "--subcell-interface-out=" + interface.path, "--drawing=" + drawing.path, "--choices=" + choices.path, "--drawing-bindings=" + drawing_bindings.path],
    )

def _written_line(template_ctx, tools, lines, name, drawn):
    """The actions that write a subcell's drawing's command line.

    Its words, a word a line, into the level's `lines`, which no step reads,
    at `<def>/draw_line.txt`, and the words of it that name the drawing's
    outputs at `<def>/draw_outputs.txt`: what a test of a drawer's lines
    reads of the subcell's drawing (ledare/layout/draw/drawing_lines.py,
    which holds the line to the outputs; ledare/layout/drawer_lines.py), as
    the drawing's own line exists only once the template has expanded.

    Args:
      template_ctx: The template's context.
      tools: The level's programs, by name, the writer, `written_line`,
        among them.
      lines: The level's `lines` directory.
      name: The subcell's def's name.
      drawn: The drawing's command line, from its step on, `arguments`, and
        the words of it that name its outputs, `outputs`.
    """
    for file, words in (("draw_line.txt", drawn.arguments), ("draw_outputs.txt", drawn.outputs)):
        written = template_ctx.declare_file(name + "/" + file, directory = lines)
        template_ctx.run(
            executable = tools["written_line"],
            inputs = depset([]),
            outputs = [written],
            arguments = [written.path] + words,
            progress_message = "Writing the drawing's line of the subcell %s of %%{label}" % name,
        )

def _script_subcell(template_ctx, subcell, chain, output_directories, tools, additional_inputs):
    """The host's run and the drawing of a script's subcell.

    As `_subcells_level` chains them: the host in place of the diagram's
    first three steps, writing what they write, and the drawing program,
    as for the block's own layout (`_script_actions`).

    Args:
      template_ctx: The template's context.
      subcell: The subcell: its `name`, its `part`, and its callees'
        `parts` and `cells`.
      chain: The arguments that the host's run and the drawing take of the
        variant.
      output_directories: The level's directories.
      tools: The host and the drawing program, by name.
      additional_inputs: The variant's files, the script among them, and
        the children's cells.

    Returns:
      The drawing's command line, from its step on, `arguments`, and the
      words of it that name its outputs, `outputs`, which the level writes
      (`_written_line`).
    """
    name = subcell.name
    variant = additional_inputs["variant"]
    children = additional_inputs["children"]
    part = subcell.part
    called = _called(subcell)
    work = output_directories["work"]
    declarations = template_ctx.declare_file(name + "/declarations.binpb", directory = work)
    statements = template_ctx.declare_file(name + "/rows_statements.binpb", directory = work)
    rows = template_ctx.declare_file(name + "/rows.binpb", directory = work)
    expanded = template_ctx.declare_file(name + "/expanded.binpb", directory = work)
    text = template_ctx.declare_file(name + "/outputs.txt", directory = work)
    template_ctx.run(
        executable = tools["script_layout"],
        # The script whole, as its function may read any of the top level's
        # values, and the children's cells, which its rows of cells place.
        inputs = depset([part] + subcell.parts + subcell.cells + subcell.interfaces, transitive = [variant, children]),
        outputs = [declarations, statements, rows, expanded, text],
        arguments = chain["host"] + [
            "--part=" + part.path,
            "--declarations=" + declarations.path,
            "--rows-statements=" + statements.path,
            "--rows=" + rows.path,
            "--expanded=" + expanded.path,
            "--text=" + text.path,
        ] + called,
        progress_message = "Evaluating the subcell %s of the procedural layout of %%{label}" % name,
    )
    cells = template_ctx.declare_file(name + "/cells.binpb", directory = output_directories["cells"])
    interface = template_ctx.declare_file(name + "/interface.binpb", directory = output_directories["cells"])
    drawing = template_ctx.declare_file(name + "/drawing.binpb", directory = output_directories["drawings"])
    drawing_bindings = template_ctx.declare_file(name + "/drawing_bindings.binpb", directory = output_directories["bindings"])
    arguments = ["draw"] + chain["draw"] + chain["children"] + [
        "--part=" + part.path,
        "--declarations=" + declarations.path,
        "--statements=" + statements.path,
        "--rows=" + rows.path,
        "--expanded=" + expanded.path,
        "--cells=" + cells.path,
        "--subcell-interface-out=" + interface.path,
        "--drawing=" + drawing.path,
        "--drawing-bindings=" + drawing_bindings.path,
    ] + called
    template_ctx.run(
        executable = tools["draw"],
        inputs = depset([declarations, statements, rows, expanded, part] + subcell.parts + subcell.cells + subcell.interfaces, transitive = [variant, children]),
        outputs = [cells, interface, drawing, drawing_bindings],
        arguments = arguments,
        progress_message = "Drawing the subcell %s of %%{label} from its procedural layout" % name,
    )
    return struct(
        arguments = arguments,
        outputs = ["--cells=" + cells.path, "--subcell-interface-out=" + interface.path, "--drawing=" + drawing.path, "--drawing-bindings=" + drawing_bindings.path],
    )

def _subcell_levels(ctx, prefix, depth, subcells, chain, tools, variant, cells):
    """The `map_directory` template of each level of a block's subcells.

    From `depth` down to 1, deepest first, each chaining its subcells'
    steps on the front end's or the plan's directory, `subcells`, and the
    level below's cells (`_subcells_level`), whose number is the block's,
    fixed at analysis; a level that no subcell reaches expands to no
    action, and its directories are none to the level above.

    Args:
      ctx: The rule's context.
      prefix: The prefix of the directories' names.
      depth: The block's `subcell_depth`.
      subcells: The directory of each subcell's files, by level.
      chain: The struct of the arguments that every step takes, whose
        `script` says which chain it is.
      tools: The steps' programs, by name.
      variant: The variant's files.
      cells: The children's cells.

    Returns:
      A list of each level's directories, level 1's first: a struct of its
      `work`, `cells`, `drawings` and, of a diagram's, `choices`, None of a
      script's, which writes none.
    """
    levels = []
    for level in range(depth, 0, -1):
        made = struct(
            work = ctx.actions.declare_directory(prefix + "level_%d_work" % level),
            cells = ctx.actions.declare_directory(prefix + "level_%d_cells" % level),
            drawings = ctx.actions.declare_directory(prefix + "level_%d_drawings" % level),
            bindings = ctx.actions.declare_directory(prefix + "level_%d_bindings" % level),
            choices = None if chain.script else ctx.actions.declare_directory(prefix + "level_%d_choices" % level),
            # Each subcell's drawing's line, which only a test of a
            # drawer's lines reads (`_written_line`).
            lines = ctx.actions.declare_directory(prefix + "level_%d_lines" % level),
        )
        inputs = {"subcells": subcells}
        if levels:
            inputs["below"] = levels[0].cells
        outputs = {"bindings": made.bindings, "cells": made.cells, "drawings": made.drawings, "lines": made.lines, "work": made.work}
        if made.choices:
            outputs["choices"] = made.choices
        ctx.actions.map_directory(
            input_directories = inputs,
            output_directories = outputs,
            tools = tools,
            additional_inputs = {"children": depset(cells), "variant": depset(variant)},
            additional_params = {
                "chain": json.encode(chain),
                "level": level,
            },
            mnemonic = "LedareSubcellsLevel%d" % level,
            implementation = _subcells_level,
        )
        levels.insert(0, made)
    return levels

def _stick_actions(ctx, info, pdk, descriptor, made):
    """The actions that draw a block's layout from its stick diagram.

    A step an action, each a program's run on build outputs, so that each
    is cached by what it reads and an edit reruns only the steps whose
    inputs it changes, and each a program of Rust's, which runs no Python:
    the front end's declarations and the expansion, Stick's programs run
    on stick_layout's line by `stick_steps` (ledare/layout/stick/
    stick_steps.rs), as diagram.py's `declarations` and `expand` run them;
    the rows placed by `place_rows`; and the drawing, by the drawing
    program (ledare/layout/draw), whose lowering is the costly CP-SAT
    solve, which the layout's outputs then hold (decisions/routing.md, "A
    block's stick diagram is drawn by a chain of build actions, ..."). A
    parent's children's cells,
    which its rows of cells place, go to the rows' step and the drawing,
    each child's Library as its own layout action drew it; neither the
    front end nor the expansion reads them, as the placed rows carry the
    cells' pins.

    The front end writes each subcell's files, `level_<k>/<def>/` of its
    directory, and the block's own declarations of its derived source
    (stick_format.md, "Subcells"), which every later step of the block
    reads in the diagram's place: named as the diagram where it is the
    diagram itself, as a diagram without subcells is, else `layout`, so
    that no step names the diagram at a line of the derived source's
    (ledare/layout/stick/diagram.py, `declarations`). Each level,
    from the block's `subcell_depth` up to 1, is a `map_directory`
    template, which chains each of its subcells' rows, expansion and
    drawing, each on the subcell's own files and the variant's
    (`_subcell_levels`, `_subcells_level`). The block's rows, expansion and drawing then read
    level 1's subcells: their parts, which the front end writes apart
    from the rest of its directory, so that an edit of a subcell that
    changes neither its part nor its cells reruns none of the block's
    steps, and the cells that their drawings drew. A diagram without
    subcells has empty levels, which run nothing, and whose directories a
    step reads as none.

    Args:
      ctx: The rule's context.
      info: The block's LedareBlockInfo, whose `diagram` is set.
      pdk: The process.
      descriptor: The PDK's binary descriptor file from `PdkInfo`.
      made: What the drawing writes, a struct of Files: `gds`, the drawn
        GDS, which the fill action fills, or a fixture's edit first
        (`_edit_action`); `cells`; and `drawing`, the golden's Drawing.

    Each drawing writes what its lowering chose, in the diagram's names
    (ledare/layout/stick/choices.proto): the block's own, of its own
    lowering alone, `<name>_<pdk>_choices.txtpb`, and each subcell's into
    its level's `choices` directory, `<def>/choices.txtpb`, a name of each
    def's own, as an output that two actions declare crashes Bazel's
    server; the layout's `choices` output group gathers them, which no
    step reads.

    Returns:
      A 4-tuple: the Files of what the steps before the drawing wrote, the
      subcells' directories among them, which the layout's `stick` output
      group gives; those of what the drawings chose, the block's file and
      each level's directory, which its `choices` output group gives; a
      struct of the routing IR Files passed to `layout_view`; and the
      drawings' lines (`_drawing_lines`).
    """
    diagram = info.diagram
    prefix = ctx.label.name.removesuffix("_layout") + "_stick_"
    declarations = ctx.actions.declare_file(prefix + "declarations.binpb")
    statements = ctx.actions.declare_file(prefix + "rows_statements.binpb")
    rows = ctx.actions.declare_file(prefix + "rows.binpb")
    expanded = ctx.actions.declare_file(prefix + "expanded.binpb")
    text = ctx.actions.declare_file(prefix + "expanded.txt")
    lowered_drawn = ctx.actions.declare_file(prefix + "drawn.binpb")
    lowered_rows = ctx.actions.declare_file(prefix + "lowered_rows.binpb")
    choices = ctx.actions.declare_file(ctx.label.name.removesuffix("_layout") + "_choices.txtpb")

    # The directory of the block's own layout's derived source, whose one
    # file's name its sources and diagnostics name: the diagram's where it
    # is the diagram itself, as a diagram without subcells or a note is,
    # the front end refusing a formula that nothing reads; else `layout`.
    source = ctx.actions.declare_directory(prefix + "source")
    subcells = ctx.actions.declare_directory(prefix + "subcells")
    parts = ctx.actions.declare_directory(prefix + "parts")
    parameters_text = ctx.actions.declare_file(prefix + "parameters_message.txtpb")
    ctx.actions.write(parameters_text, "# proto-message: %s\n" % info.script.parameters_message)
    parameters = ctx.file.parameters_binary
    circuit = _single(ctx.attr.schematic_circuit, "_schematic_circuit.binpb")
    images = _single(ctx.attr.schematic_circuit, "_net_images.binpb")
    bindings = _schematic_bindings(ctx)
    common = [
        "--block=" + info.block,
        "--variant=" + info.block.rpartition(":")[2],
        "--pdk=" + pdk,
        "--descriptors=" + diagram.descriptors.path,
        "--pdks=" + ",".join(diagram.pdks),
        "--pdk-descriptors=" + ctx.file._pdk_descriptors.path,
        "--parameters-text=" + parameters_text.path,
        "--parameters=" + parameters.path,
        "--circuit-in=" + circuit.path,
        "--images=" + images.path,
        "--pdk-descriptor=" + descriptor.path,
    ]
    bindings_flag = ["--schematic-bindings=" + bindings.path] if bindings != None else []
    bindings_files = [bindings] if bindings != None else []
    draw_common = common + bindings_flag
    variant = [ctx.file._pdk_descriptors, diagram.descriptors, parameters_text, parameters, circuit, images, descriptor]
    draw_variant = variant + bindings_files

    # The children's cells and field-keyed bindings (with published physical
    # interface + producer expectation for checked children): both the rows'
    # step and the drawing receive each child's cells and distinct binding.
    children = _children_cells(info, pdk)
    cells, child_files, child_binding_flags, child_cells = _child_binding_inputs(children)
    rows_variant = [
        "--block=" + info.block,
        "--pdk=" + pdk,
        "--descriptors=" + diagram.descriptors.path,
        "--parameters-text=" + parameters_text.path,
        "--parameters=" + parameters.path,
        "--circuit=" + circuit.path,
        "--pdk-descriptor=" + descriptor.path,
    ] + bindings_flag + ["--cells=" + c.path for c in cells] + child_binding_flags
    program = ctx.attr._stick_steps[DefaultInfo].files_to_run
    declare = ctx.attr._stick_declarations[DefaultInfo].files_to_run
    expand = ctx.attr._stick_expand[DefaultInfo].files_to_run
    place_rows = ctx.attr._place_rows[DefaultInfo].files_to_run
    written_line = ctx.attr._written_line[DefaultInfo].files_to_run
    draw = ctx.attr._draw[DefaultInfo].files_to_run
    ctx.actions.run(
        executable = program,
        tools = [declare],
        arguments = ["declarations"] + common + [
            "--diagram=" + diagram.file.path,
            "--stick-declarations=" + declare.executable.path,
            "--output=" + declarations.path,
            "--statements=" + statements.path,
            "--subcell-depth=%d" % diagram.subcell_depth,
            "--subcells=" + subcells.path,
            "--parts=" + parts.path,
            "--source=" + source.path,
        ],
        inputs = [diagram.file] + variant,
        outputs = [declarations, statements, source, subcells, parts],
        mnemonic = "LedareStickDeclarations",
        progress_message = "Reading the stick diagram of %{label} in its variant",
    )

    # Each level's chains, deepest first, each subcell's on its own files
    # alone and its callees', of the level below, whose cells the template
    # reads once their level has drawn them.
    levels = _subcell_levels(
        ctx,
        prefix,
        diagram.subcell_depth,
        subcells,
        struct(script = False, common = common, draw_common = draw_common, rows = rows_variant, children = child_cells, diagram = diagram.file.path),
        {"draw": draw, "place_rows": place_rows, "stick_expand": expand, "stick_steps": program, "written_line": written_line},
        draw_variant,
        child_files,
    )

    # The block's own steps read its derived source and level 1's subcells:
    # their parts, and the cells that their drawings drew.
    common = common + ["--diagram=" + source.path]
    draw_common = draw_common + ["--diagram=" + source.path]
    called = ["--subcells=" + parts.path]
    drawn_cells = ["--subcell-cells=" + levels[0].cells.path]
    placed = ["--declarations=" + declarations.path, "--statements=" + statements.path]
    ctx.actions.run(
        # A program of Rust's, place_rows (ledare/layout/rows/place_rows.rs),
        # which runs no Python: an edit of Ledare's Python places no rows
        # again.
        executable = place_rows,
        arguments = rows_variant + [
            # Named, never read: its name is in what a refusal says, beside
            # the declarations' sources, which name its derived source.
            "--diagram=" + diagram.file.path,
            "--output=" + rows.path,
        ] + placed + called + drawn_cells,
        # Not the diagram, which it doesn't read: an edit of the diagram
        # that declares the same rows places none again.
        inputs = [declarations, statements, diagram.descriptors, parameters_text, parameters, circuit, descriptor, parts, levels[0].cells] + bindings_files + child_files,
        outputs = [rows],
        mnemonic = "LedareStickRows",
        progress_message = "Placing the rows of the stick diagram of %{label}",
    )
    ctx.actions.run(
        executable = program,
        tools = [expand],
        arguments = ["expand"] + common + called + [
            "--stick-expand=" + expand.executable.path,
            "--rows=" + rows.path,
            "--output=" + expanded.path,
            "--text=" + text.path,
        ],
        inputs = [source, rows, parts] + variant,
        outputs = [expanded, text],
        mnemonic = "LedareStickExpand",
        progress_message = "Expanding the stick diagram of %{label} on its rows",
    )
    local_drawing_bindings = (
        ctx.actions.declare_file(prefix + "local_drawing_bindings.binpb") if levels else made.drawing_bindings
    )
    arguments = ["draw"] + draw_common + placed + called + drawn_cells + [
        "--rows=" + rows.path,
        "--expanded=" + expanded.path,
        "--gds=" + made.gds.path,
        "--cells=" + made.cells.path,
        "--drawing=" + made.drawing.path,
        "--drawn-circuit=" + made.drawn_circuit.path,
        "--circuit=" + ctx.outputs.circuit.path,
        "--choices=" + choices.path,
        "--drawn=" + lowered_drawn.path,
        "--lowered-rows=" + lowered_rows.path,
        "--drawing-bindings=" + local_drawing_bindings.path,
    ] + (["--authored-interface-out=" + made.authored_interface.path] if made.authored_interface != None else []) + child_cells
    inputs = [source, declarations, statements, rows, expanded, parts, levels[0].cells] + draw_variant + child_files
    outputs = [made.gds, made.cells, made.drawing, made.drawn_circuit, ctx.outputs.circuit, choices, lowered_drawn, lowered_rows, local_drawing_bindings] + ([made.authored_interface] if made.authored_interface != None else [])
    ctx.actions.run(
        executable = draw,
        arguments = arguments,
        # Every subcell's cells, so that every subcell's chain runs, as an
        # expanded action runs only where an output that is asked for needs
        # it. Subcell `bindings` directories are intentionally excluded so
        # comment/span edits inside subcells never invalidate ancestor draw
        # solves.
        inputs = inputs,
        outputs = outputs,
        mnemonic = "LedareLayout",
        progress_message = "Drawing the layout of %{label} from its stick diagram",
    )
    if levels:
        _merge_drawing_bindings_action(
            ctx,
            made.cells,
            local_drawing_bindings,
            levels,
            made.drawing_bindings,
        )
    stick = [declarations, statements, source, subcells, parts, rows, expanded, text] + [
        directory
        for made in levels
        for directory in (made.work, made.cells, made.drawings)
    ]
    view_inputs = struct(
        declarations = declarations,
        drawn = lowered_drawn,
        expanded = expanded,
        lowered_rows = lowered_rows,
        rows = rows,
        source = source,
        statements = statements,
    )
    lines = _drawing_lines(ctx, arguments, _outputs_of(arguments, outputs), inputs + [subcells], subcells, levels)
    return stick, [choices] + [made.choices for made in levels], view_inputs, lines

def _script_actions(ctx, info, pdk, descriptor, made):
    """The actions that draw a block's layout from its procedural layout.

    Two, each a program's run on build outputs, as a diagram's steps are
    (`_stick_actions`): the host's, `script_layout`, a program of Rust's
    that runs no Python, which evaluates the script in the variant and
    writes what Stick's first three steps write of a diagram, the rows'
    declarations, the statements that they draw by, the rows placed and
    the `Expanded`, with its outputs as text; and the drawing, the drawing
    program's (ledare/layout/draw), `draw` with `--script=` in place of
    `--diagram=`, as a diagram's,
    which places the rows again, fails where they differ from the host's,
    states the statements, lowers the graph once and finishes
    (decisions/routing.md, "A block's procedural layout is drawn
    by two build actions, ..."). A parent's children's cells, which its
    rows of cells place, go to both, each child's Library as its own
    layout action drew it, as a diagram's go to its rows' step and its
    drawing: the host's `--cells`, the drawing's `--child-cells`.

    A script's subcells (procedural_layouts.md, "Subcells") are drawn as a
    diagram's are, the host in place of Stick's front end and of each
    subcell's rows and expansion (decisions/routing.md, "A diagram's
    subcells are drawn by chains of their own, ..."): the host's plan
    first, `script_layout --plan`, an action of its own, which writes each
    subcell's part and calls at its level, as the front end writes a
    diagram's, and level 1's parts apart (`--parts`); then each level,
    from the block's `subcell_depth` up to 1, the diagram's
    `map_directory` template, which chains each of its subcells' host run
    and drawing (`_subcell_levels`, `_script_subcell`); then the block's
    two actions, given level 1's parts and the cells that their drawings
    drew (`--subcells`, `--subcell-cells`), the drawing's every subcell's,
    at every level, so that every subcell's chain runs. A script without
    subcells plans none, and its levels expand to no action. Every action
    reads the script itself, as a subcell's function may read any of its
    top level's values and each drawing quotes its lines, so that an edit
    of the script, a comment's included, reruns each of them, whatever the
    steps before it wrote, which a diagram's derived sources spare it;
    cells of the same bytes spare only the checks that read them.

    Args:
      ctx: The rule's context.
      info: The block's LedareBlockInfo, whose `layout_script` is set.
      pdk: The process.
      descriptor: The PDK's binary descriptor file from `PdkInfo`.
      made: What the drawing writes, a struct of Files: `gds`, the drawn
        GDS, which the fill action fills, or a fixture's edit first
        (`_edit_action`); `cells`; and `drawing`, the golden's Drawing.

    Returns:
      A 3-tuple: the Files of what the host's actions wrote, the plan's and
      the subcells' directories among them, which the layout's
      `layout_script` output group gives; a struct of the routing IR Files
      passed to `layout_view`; and the drawings' lines (`_drawing_lines`).
    """
    script = info.layout_script
    prefix = ctx.label.name.removesuffix("_layout") + "_layout_script_"
    declarations = ctx.actions.declare_file(prefix + "declarations.binpb")
    statements = ctx.actions.declare_file(prefix + "rows_statements.binpb")
    rows = ctx.actions.declare_file(prefix + "rows.binpb")
    expanded = ctx.actions.declare_file(prefix + "expanded.binpb")
    text = ctx.actions.declare_file(prefix + "outputs.txt")
    lowered_drawn = ctx.actions.declare_file(prefix + "drawn.binpb")
    lowered_rows = ctx.actions.declare_file(prefix + "lowered_rows.binpb")
    subcells = ctx.actions.declare_directory(prefix + "subcells")
    parts = ctx.actions.declare_directory(prefix + "parts")
    parameters_text = ctx.actions.declare_file(prefix + "parameters_message.txtpb")
    ctx.actions.write(parameters_text, "# proto-message: %s\n" % info.script.parameters_message)
    parameters = ctx.file.parameters_binary
    circuit = _single(ctx.attr.schematic_circuit, "_schematic_circuit.binpb")
    bindings = _schematic_bindings(ctx)
    bindings_flag = ["--schematic-bindings=" + bindings.path] if bindings != None else []
    bindings_files = [bindings] if bindings != None else []
    variant = [script.file, script.descriptors, parameters_text, parameters, circuit, descriptor]
    draw_variant = variant + bindings_files
    children = _children_cells(info, pdk)
    cells, child_files, child_binding_flags, child_cells = _child_binding_inputs(children)
    host = ctx.attr._script_layout[DefaultInfo].files_to_run
    draw = ctx.attr._draw[DefaultInfo].files_to_run
    written_line = ctx.attr._written_line[DefaultInfo].files_to_run
    hosted = [
        "--script=" + script.file.path,
        # The path that its errors name, the script's in the source
        # tree, as a block's targets name it wherever they build.
        "--name=" + script.file.short_path,
        "--descriptors=" + script.descriptors.path,
        "--parameters-text=" + parameters_text.path,
        "--parameters=" + parameters.path,
        "--circuit=" + circuit.path,
        "--pdk-descriptor=" + descriptor.path,
        "--subcell-depth=%d" % script.subcell_depth,
    ]
    ctx.actions.run(
        executable = host,
        arguments = hosted + ["--plan=" + subcells.path, "--parts=" + parts.path],
        # Not the children's cells, which the plan, stopping each function
        # at its `place_rows`, never places, as the front end reads none.
        inputs = variant,
        outputs = [subcells, parts],
        mnemonic = "LedareScriptPlan",
        progress_message = "Planning the subcells of the procedural layout of %{label}",
    )
    hosted = hosted + bindings_flag + ["--cells=" + c.path for c in cells] + child_binding_flags
    drawing = [
        "--block=" + info.block,
        "--variant=" + info.block.rpartition(":")[2],
        "--pdk=" + pdk,
        "--script=" + script.file.path,
        "--descriptors=" + script.descriptors.path,
        "--pdks=" + ",".join(script.pdks),
        "--parameters-text=" + parameters_text.path,
        "--parameters=" + parameters.path,
        "--circuit-in=" + circuit.path,
        "--pdk-descriptor=" + descriptor.path,
    ] + bindings_flag
    levels = _subcell_levels(
        ctx,
        prefix,
        script.subcell_depth,
        subcells,
        struct(script = True, host = hosted, draw = drawing, children = child_cells),
        {"draw": draw, "script_layout": host, "written_line": written_line},
        draw_variant,
        child_files,
    )
    called = ["--subcells=" + parts.path, "--subcell-cells=" + levels[0].cells.path]
    ctx.actions.run(
        executable = host,
        arguments = hosted + called + [
            "--declarations=" + declarations.path,
            "--rows-statements=" + statements.path,
            "--rows=" + rows.path,
            "--expanded=" + expanded.path,
            "--text=" + text.path,
        ],
        inputs = draw_variant + child_files + [parts, levels[0].cells],
        outputs = [declarations, statements, rows, expanded, text],
        mnemonic = "LedareScriptLayout",
        progress_message = "Evaluating the procedural layout of %{label}",
    )
    local_drawing_bindings = (
        ctx.actions.declare_file(prefix + "local_drawing_bindings.binpb") if levels else made.drawing_bindings
    )
    arguments = ["draw"] + drawing + called + [
        "--declarations=" + declarations.path,
        "--statements=" + statements.path,
        "--rows=" + rows.path,
        "--expanded=" + expanded.path,
        "--gds=" + made.gds.path,
        "--cells=" + made.cells.path,
        "--drawing=" + made.drawing.path,
        "--drawn-circuit=" + made.drawn_circuit.path,
        "--circuit=" + ctx.outputs.circuit.path,
        "--drawn=" + lowered_drawn.path,
        "--lowered-rows=" + lowered_rows.path,
        "--drawing-bindings=" + local_drawing_bindings.path,
    ] + (["--authored-interface-out=" + made.authored_interface.path] if made.authored_interface != None else []) + child_cells
    inputs = [declarations, statements, rows, expanded, parts, levels[0].cells] + draw_variant + child_files
    outputs = [made.gds, made.cells, made.drawing, made.drawn_circuit, ctx.outputs.circuit, lowered_drawn, lowered_rows, local_drawing_bindings] + ([made.authored_interface] if made.authored_interface != None else [])
    ctx.actions.run(
        executable = draw,
        arguments = arguments,
        # The script too, which it reads to place a conflict of the
        # lowering's at its lines, as a diagram's drawing reads the diagram;
        # and every subcell's cells, so that every subcell's chain runs.
        # Subcell `bindings` directories are intentionally excluded so
        # ancestor draw actions never depend on subcell `DrawingBindings`.
        inputs = inputs,
        outputs = outputs,
        mnemonic = "LedareLayout",
        progress_message = "Drawing the layout of %{label} from its procedural layout",
    )
    if levels:
        _merge_drawing_bindings_action(
            ctx,
            made.cells,
            local_drawing_bindings,
            levels,
            made.drawing_bindings,
        )
    files = [declarations, statements, rows, expanded, text, subcells, parts] + [
        directory
        for made in levels
        for directory in (made.work, made.cells, made.drawings)
    ]
    view_inputs = struct(
        declarations = declarations,
        drawn = lowered_drawn,
        expanded = expanded,
        lowered_rows = lowered_rows,
        rows = rows,
        source = script.file,
        statements = statements,
    )
    return files, view_inputs, _drawing_lines(ctx, arguments, _outputs_of(arguments, outputs), inputs + [subcells], subcells, levels)

def _outputs_of(arguments, outputs):
    """The words of a drawing's command line that name its outputs.

    Each of `outputs`, the Files that the drawing's action declares, named
    by one word of `arguments`, `--<flag>=<path>`; failing where one is
    named by none, as a test of a drawer's lines holds the line to them.

    Args:
      arguments: The drawing's command line, from its step on.
      outputs: The Files that its action declares.

    Returns:
      The words, in the order of `outputs`.
    """
    by_path = {word.partition("=")[2]: word for word in arguments if "=" in word}
    missing = [f.path for f in outputs if f.path not in by_path]
    if missing:
        fail("the drawing's command line names none of its outputs %s" % ", ".join(missing))
    return [by_path[f.path] for f in outputs]

def _drawing_lines(ctx, arguments, outputs, inputs, plan, levels):
    """The command lines of the layout's own drawings, as its actions ran them.

    What a test of a drawer's lines in a tool's process
    (ledare/layout/drawer_lines.py, which a fixture's `<name>_drawer_lines_test`
    runs) holds the drawer to, through ledare/layout/draw/drawing_lines.py,
    in the layout's output groups `drawing_lines`, the manifest, and
    `drawing_lines_files`, every file of the lines: the block's
    own drawing's command line, which this writes, a word a line, and each
    subcell's, which its level wrote into its `lines` (`_written_line`), and
    every file that they read, which the test's runfiles hold. Its manifest
    names them, an entry a line, each place by its path in the runfiles:
    the block's `line`; each `output`, the word of the line that names a
    File that the drawing's action declares, which the test holds the line
    to; the subcells' `plan`, the front end's or the host's directory of
    them, by level, which it holds the levels to, a line for each subcell;
    and each `level`, by its number, its `lines`.

    Args:
      ctx: The rule's context.
      arguments: The block's own drawing's command line, from its step on.
      outputs: The words of it that name the drawing's outputs.
      inputs: The Files that the block's drawing reads, and the subcells'
        directory, of which each subcell's files are read.
      plan: The front end's or the host's directory of the subcells.
      levels: Each level's directories, as `_subcell_levels` gives them,
        level 1's first.

    Returns:
      A struct of the manifest, `manifest`, and every File that the lines
      read, `files`.
    """
    stem = ctx.label.name.removesuffix("_layout")
    line = ctx.actions.declare_file(stem + "_draw_line.txt")
    ctx.actions.write(line, "".join([word + "\n" for word in arguments]))
    manifest = ctx.actions.declare_file(stem + "_drawing_lines.txt")
    entries = ["line " + rlocationpath(ctx, line)]
    entries += ["output " + word for word in outputs]
    entries.append("plan " + rlocationpath(ctx, plan))
    entries += ["level %d %s" % (k + 1, rlocationpath(ctx, made.lines)) for k, made in enumerate(levels)]
    ctx.actions.write(manifest, "".join([entry + "\n" for entry in entries]))
    files = [line, manifest] + inputs + [
        directory
        for made in levels
        for directory in (made.work, made.cells, made.drawings, made.choices, made.lines)
        if directory != None
    ]
    return struct(manifest = manifest, files = files)

def _merge_drawing_bindings_action(ctx, cells, local_bindings, levels, output):
    """Merges flattened subcell `DrawingBindings` bottom-up outside `draw`.

    Runs `physical_interface_tool merge-bindings` after `LedareLayout` and
    every `LedareSubcellsLevel<k>` action, taking all levels' `bindings`
    directories in level order (`level_1` .. `level_depth`). Because neither
    ancestor `LedareSubcellsLevel*` actions nor `LedareLayout` read any
    subcell `drawing_bindings.binpb`, source-span-only edits in a subcell
    cannot invalidate ancestor CP-SAT draw solves.
    """
    tool = ctx.attr._physical_interface_tool[DefaultInfo].files_to_run
    args = [
        "merge-bindings",
        "--cells=" + cells.path,
        "--local-bindings=" + local_bindings.path,
        "--output=" + output.path,
    ] + ["--subcell-bindings-dir=" + level.bindings.path for level in levels]
    ctx.actions.run(
        executable = tool,
        arguments = args,
        inputs = [cells, local_bindings] + [level.bindings for level in levels],
        outputs = [output],
        mnemonic = "LedareMergeDrawingBindings",
        progress_message = "Merging subcell drawing bindings of %{label}",
    )

def _require_layout_tool(ctx, pdk_info, kind):
    """Returns `pdk_info`'s layout tool of `kind`, failing at analysis if unset."""
    tool = getattr(pdk_info, kind)
    if tool == None:
        fail("%s: PDK %s (%s) names no %s layout tool; set `%s` on `ledare_pdk`" % (
            ctx.label,
            pdk_info.name,
            pdk_info.label,
            kind,
            kind,
        ))
    return tool

def _physical_interface_actions(ctx, info, pdk, descriptor, children, bindings, raw_drawing_bindings, bound_drawing_bindings, authored, candidate, report, physical_interface, interface_identity):
    """Emits the candidate physical interface + report and (when checked) gates publication.

    Action 1 (`LedarePhysicalInterfaceEmit`) always writes `candidate` and
    `report` (even on check failure) so viewers and inspection targets never
    depend on validation success.

    When `authored` (`interface_declarations`) is provided, Action 2
    (`LedarePhysicalInterfaceValidate`) runs as the strict publishing gate that
    emits BOTH `physical_interface` and its sibling producer expectation
    `interface_identity` ONLY when `report.checked && report.passed`, all
    digests/fingerprints/PDK rules match, and every consumed child's checked
    interface matches its producer-generated expectation.

    Legacy blocks without `interface_declarations` stay geometry-only: they
    emit unvalidated inspection outputs (`checked=false, passed=false`) and
    NEVER run `LedarePhysicalInterfaceValidate` or publish an unchecked
    `physical_interface`. Neither action depends on any child's matching
    judgment, bench, simulation, or sign-off.
    """
    tool = ctx.attr._physical_interface_tool[DefaultInfo].files_to_run
    child_args = [
        "--child=%s|%s|%s|%s|%s" % (field, c.path, iface.path, ident.path, str(child.label))
        for field, child, c, iface, ident in children
        if iface != None
    ]
    child_inputs = [
        f
        for _, _, c, iface, ident in children
        if iface != None
        for f in (c, iface, ident)
    ]
    emit_args = [
        "emit",
        "--cells=" + ctx.outputs.cells.path,
        "--circuit=" + ctx.outputs.circuit.path,
        "--pdk-descriptor=" + descriptor.path,
        "--target-label=" + str(info.label),
        "--pdk=" + pdk,
        "--candidate=" + candidate.path,
        "--report=" + report.path,
    ]
    emit_inputs = [ctx.outputs.cells, ctx.outputs.circuit, descriptor] + child_inputs
    emit_outputs = [candidate, report]
    if authored != None:
        emit_args.append("--checked")
        emit_args.append("--authored-interface=" + authored.path)
        emit_inputs.append(authored)
    if bindings != None:
        emit_args.append("--bindings=" + bindings.path)
        emit_inputs.append(bindings)
    if raw_drawing_bindings != None:
        emit_args.append("--drawing-bindings=" + raw_drawing_bindings.path)
        emit_inputs.append(raw_drawing_bindings)
    if bound_drawing_bindings != None:
        emit_args.append("--bound-drawing-bindings=" + bound_drawing_bindings.path)
        emit_outputs.append(bound_drawing_bindings)
    emit_args += child_args
    ctx.actions.run(
        executable = tool,
        arguments = emit_args,
        inputs = emit_inputs,
        outputs = emit_outputs,
        mnemonic = "LedarePhysicalInterfaceEmit",
        progress_message = "Emitting the physical interface candidate and report of %{label}",
    )

    if authored == None:
        return

    validate_args = [
        "validate",
        "--candidate=" + candidate.path,
        "--report=" + report.path,
        "--cells=" + ctx.outputs.cells.path,
        "--circuit=" + ctx.outputs.circuit.path,
        "--authored-interface=" + authored.path,
        "--pdk-descriptor=" + descriptor.path,
        "--target-label=" + str(info.label),
        "--pdk=" + pdk,
        "--output=" + physical_interface.path,
        "--output-identity=" + interface_identity.path,
    ]
    validate_inputs = [candidate, report, ctx.outputs.cells, ctx.outputs.circuit, authored, descriptor] + child_inputs
    if bindings != None:
        validate_args.append("--bindings=" + bindings.path)
        validate_inputs.append(bindings)
    validate_args += child_args
    ctx.actions.run(
        executable = tool,
        arguments = validate_args,
        inputs = validate_inputs,
        outputs = [physical_interface, interface_identity],
        mnemonic = "LedarePhysicalInterfaceValidate",
        progress_message = "Validating and publishing the physical interface of %{label}",
    )

def _block_layout_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    pdk = ctx.attr.pdk
    check_process(info, pdk)
    check_layout(info)
    pdk_info = info.pdks[pdk]
    fill_tool = _require_layout_tool(ctx, pdk_info, "fill")
    descriptor = pdk_info.descriptor
    parameters_file = info.parameters_files[pdk]

    # The layout as drawn, which the fill action fills.
    stem = ctx.label.name.removesuffix("_layout")
    drawn = ctx.actions.declare_file(ctx.outputs.gds.basename.removesuffix(".gds") + "_drawn.gds")
    authored_decl = ctx.file.interface_declarations or info.interface_declarations.get(pdk)
    checked_from_layout = ctx.attr.checked_interface or getattr(info, "checked_interface", False)
    if authored_decl != None and checked_from_layout:
        fail("%s: cannot set both interface_declarations and checked_interface" % ctx.label)
    authored_from_draw = ctx.actions.declare_file(stem + "_authored_interface.binpb") if checked_from_layout else None
    authored = authored_decl or authored_from_draw
    interface_candidate = ctx.actions.declare_file(stem + "_interface_candidate.binpb")
    interface_report = ctx.actions.declare_file(stem + "_interface_report.binpb")
    if authored != None:
        physical_interface = ctx.outputs.physical_interface or ctx.actions.declare_file(stem + "_physical_interface.binpb")
        interface_identity = ctx.outputs.interface_identity or ctx.actions.declare_file(stem + "_interface_identity.binpb")
        outputs = [
            ctx.outputs.gds,
            ctx.outputs.cells,
            ctx.outputs.drawing,
            ctx.outputs.circuit,
            physical_interface,
            interface_identity,
        ]
    else:
        if ctx.outputs.physical_interface != None or ctx.outputs.interface_identity != None:
            fail("%s: physical_interface and interface_identity outputs require interface_declarations or checked_interface" % ctx.label)
        physical_interface = None
        interface_identity = None
        outputs = [ctx.outputs.gds, ctx.outputs.cells, ctx.outputs.drawing, ctx.outputs.circuit]

    # The circuit as drawn, its cells' dummies and turned capacitors among
    # its devices, of which `layout_lvs` writes LVS's reference netlist.
    drawn_circuit = ctx.actions.declare_file(ctx.outputs.gds.basename.removesuffix(".gds") + "_drawn_circuit.binpb")

    # A fixture's edit (`layout_edit`): the drawing writes its files under
    # names of their own, which the edit reads and writes again as the
    # layout's, so that the fill and every check read the edited cells.
    # Because `layout_edit` mutates shapes and pins after drawing without
    # rewriting `DrawingBindings`, the pre-edit provenance stays under the
    # unedited name in the `edit` output group and is not exposed on
    # `LedareLayoutInfo.drawing_bindings` or passed to interface emission.
    if info.layout_edit:
        unedited_stem = stem + "_unedited"
        raw_drawing_bindings = None
        bound_drawing_bindings = None
        drawing_bindings = None
        edited = struct(gds = drawn, cells = ctx.outputs.cells, drawing = ctx.outputs.drawing, drawn_circuit = drawn_circuit, drawing_bindings = None, authored_interface = None)
        made = struct(
            gds = ctx.actions.declare_file(unedited_stem + "_drawn.gds"),
            cells = ctx.actions.declare_file(unedited_stem + "_cells.binpb"),
            drawing = ctx.actions.declare_file(unedited_stem + "_drawing.binpb"),
            drawn_circuit = drawn_circuit,
            drawing_bindings = ctx.actions.declare_file(unedited_stem + "_drawing_bindings.binpb"),
            authored_interface = authored_from_draw,
        )
    elif authored != None:
        raw_drawing_bindings = ctx.actions.declare_file(stem + "_raw_drawing_bindings.binpb")
        bound_drawing_bindings = ctx.actions.declare_file(stem + "_drawing_bindings.binpb")
        drawing_bindings = bound_drawing_bindings
        made = struct(gds = drawn, cells = ctx.outputs.cells, drawing = ctx.outputs.drawing, drawn_circuit = drawn_circuit, drawing_bindings = raw_drawing_bindings, authored_interface = authored_from_draw)
        edited = made
    else:
        raw_drawing_bindings = ctx.actions.declare_file(stem + "_drawing_bindings.binpb")
        bound_drawing_bindings = None
        drawing_bindings = raw_drawing_bindings
        made = struct(gds = drawn, cells = ctx.outputs.cells, drawing = ctx.outputs.drawing, drawn_circuit = drawn_circuit, drawing_bindings = raw_drawing_bindings, authored_interface = None)
        edited = made
    stick, choices, stick_view, stick_lines = _stick_actions(ctx, info, pdk, descriptor, made) if info.diagram else ([], [], None, None)
    script, script_view, script_lines = _script_actions(ctx, info, pdk, descriptor, made) if info.layout_script else ([], None, None)
    view = stick_view or script_view
    lines = stick_lines or script_lines
    if info.layout_edit:
        _edit_action(ctx, info, pdk, descriptor, parameters_file, made, edited)

    children = _children_cells(info, pdk)
    _physical_interface_actions(
        ctx,
        info,
        pdk,
        descriptor,
        children,
        _schematic_bindings(ctx),
        raw_drawing_bindings,
        bound_drawing_bindings,
        authored,
        interface_candidate,
        interface_report,
        physical_interface,
        interface_identity,
    )

    # What the fill left out of each placement of a block's fill, beside the
    # filled GDS (ledare/layout/fill/fill_removed.proto), and a separate action
    # that counts the top cell's own fill when mirrored across the middle
    # against across the axis alone (fill_mirrored.proto), consumed only by
    # sign-off so a failure there never blocks the filled GDS.
    fill_removed = ctx.actions.declare_file(ctx.outputs.gds.basename.removesuffix(".gds") + "_fill_removed.binpb")
    _fill(ctx, pdk_info, fill_tool, drawn, fill_removed)
    fill_mirrored = ctx.actions.declare_file(ctx.outputs.gds.basename.removesuffix(".gds") + "_fill_mirrored.binpb")
    _fill_mirrored(ctx, pdk_info, fill_tool, drawn, fill_mirrored)
    return [
        # In the runfiles of what has it in its `data`, as a genrule's
        # outputs are.
        DefaultInfo(files = depset(outputs), data_runfiles = ctx.runfiles(files = outputs)),
        # `gds`: the GDS as drawn and as filled, the two that the PDK's tools
        # read, for framework_tests' round trip through the GDS crate.
        # `edit`: what the drawing wrote, which a fixture's edit read, for
        # the fixture's test of what it added (`layout_edit`); none without.
        # `drawing_lines`: the manifest of the drawings' command lines, which
        # a test of a drawer's lines reads (`_drawing_lines`), and
        # `drawing_lines_files` every file of the lines.
        # `fill_mirrored`: polygon counts where the layout's fill is mirrored
        # across the middle against across the axis alone
        # (ledare/layout/fill/fill_mirrored.proto), in binary.
        # `fill_removed`: what the fill left out of each placement of a
        # block's fill (ledare/layout/fill/fill_removed.proto), in binary.
        # `interface_candidate` and `interface_report`: unvalidated candidate
        # and inspection report written even when validation fails.
        # `physical_interface` and `interface_identity`: validated published
        # interface contract and its sibling producer expectation (empty for
        # legacy layouts without `interface_declarations`).
        OutputGroupInfo(
            choices = depset(choices),
            drawing_bindings = depset([drawing_bindings] if drawing_bindings != None else []),
            drawing_lines = depset([lines.manifest]),
            drawing_lines_files = depset(lines.files),
            edit = depset([made.gds, made.cells, made.drawing, made.drawing_bindings] if info.layout_edit else []),
            fill_mirrored = depset([fill_mirrored]),
            fill_removed = depset([fill_removed]),
            gds = depset([drawn, ctx.outputs.gds]),
            interface_candidate = depset([interface_candidate]),
            interface_identity = depset([interface_identity] if interface_identity != None else []),
            interface_report = depset([interface_report]),
            layout_script = depset(script),
            physical_interface = depset([physical_interface] if physical_interface != None else []),
            stick = depset(stick),
        ),
        LedareLayoutInfo(
            block = info.block,
            cells = ctx.outputs.cells,
            circuit = ctx.outputs.circuit,
            drawing = ctx.outputs.drawing,
            drawing_bindings = drawing_bindings,
            drawn_circuit = drawn_circuit,
            fill_mirrored = fill_mirrored,
            fill_removed = fill_removed,
            gds = ctx.outputs.gds,
            interface_candidate = interface_candidate,
            interface_identity = interface_identity,
            interface_report = interface_report,
            label = info.label,
            pdk = pdk,
            pdk_info = pdk_info,
            physical_interface = physical_interface,
        ),
        LedareLayoutViewInfo(
            block = info.block,
            cells = ctx.outputs.cells,
            child_interfaces = {
                field: iface
                for field, _, _, iface, _ in children
                if iface != None
            },
            circuit = ctx.outputs.circuit,
            declarations = view.declarations if view else None,
            drawn = view.drawn if view else None,
            expanded = view.expanded if view else None,
            gds = ctx.outputs.gds,
            interface_candidate = interface_candidate,
            interface_identity = interface_identity,
            interface_report = interface_report,
            lowered_rows = view.lowered_rows if view else None,
            pdk = pdk,
            physical_interface = physical_interface,
            rows = view.rows if view else None,
            rows_statements = view.statements if view else None,
            source = view.source if view else None,
        ),
    ]

def _edit_action(ctx, info, pdk, descriptor, parameters_file, made, edited):
    """The action that runs a fixture's edit of what its layout drew.

    The edit is `layout_edit` of `ledare_block`, a fixture's own: it reads
    the cells, the drawn GDS and the golden's Drawing that the drawing
    wrote, `made`, and writes them again, `edited`, which the fill and every
    check read.
    """
    ctx.actions.run(
        executable = info.layout_edit,
        arguments = [
            "--pdk=" + pdk,
            "--parameters-file=" + parameters_file.path,
            "--pdk-descriptor=" + descriptor.path,
            "--cells-in=" + made.cells.path,
            "--gds-in=" + made.gds.path,
            "--drawing-in=" + made.drawing.path,
            "--cells=" + edited.cells.path,
            "--gds=" + edited.gds.path,
            "--drawing=" + edited.drawing.path,
        ],
        inputs = [parameters_file, descriptor, made.cells, made.gds, made.drawing],
        outputs = [edited.gds, edited.cells, edited.drawing],
        mnemonic = "LedareLayoutEdit",
        progress_message = "Editing the layout of %{label} by its fixture's own program",
    )

def _reference_netlist(ctx, descriptor, spice_card_format, drawn_circuit, spice, lvs_tool):
    """The action that writes LVS's netlist of the circuit as drawn.

    So that one writer of SPICE writes it, whichever program drew the layout
    (ledare/toolbox/lvs/reference_netlist.rs), by the PDK's cards' facts that
    the LVS tool takes, `spice_card_format`, by which the netlists write its cells.
    """
    ctx.actions.run(
        executable = lvs_tool.reference_netlist_program,
        arguments = [
            "--circuit=" + drawn_circuit.path,
            "--pdk-descriptor=" + descriptor.path,
            "--spice-card-format=" + spice_card_format.path,
            "--spice=" + spice.path,
        ],
        inputs = [drawn_circuit, descriptor, spice_card_format],
        outputs = [spice],
        mnemonic = lvs_tool.reference_netlist_mnemonic,
        progress_message = lvs_tool.reference_netlist_progress_message or "Writing the netlist that LVS compares the layout of %{label} with",
    )

def _require_fill_config(ctx, fill_tool):
    """Returns `fill_tool`'s single FillConfig file, failing at analysis otherwise."""
    config_files = fill_tool.config.to_list()
    if len(config_files) != 1:
        fail("%s: fill layout tool %s must declare exactly one config file (got %d)" % (
            ctx.label,
            fill_tool.label,
            len(config_files),
        ))
    return config_files[0]

def _fill(ctx, pdk_info, fill_tool, drawn, fill_removed):
    """The action that fills the drawn layout with the PDK's fill.

    It writes the filled GDS and, beside it, `fill_removed`: what the fill
    left out of each placement of a block's fill under the metal that its
    placers draw over it (ledare/layout/fill/fill_removed.proto).
    """
    klayout = fill_tool.tools["klayout"]
    magic = fill_tool.tools["magic"]
    config = _require_fill_config(ctx, fill_tool)
    direct_inputs = [drawn, ctx.outputs.cells, ctx.outputs.circuit, pdk_info.manifest, pdk_info.descriptor, config]
    if pdk_info.root != None:
        direct_inputs.append(pdk_info.root)
    ctx.actions.run(
        executable = fill_tool.program,
        tools = [klayout, magic],
        arguments = [
            "--drawn=" + drawn.path,
            "--cells=" + ctx.outputs.cells.path,
            "--circuit=" + ctx.outputs.circuit.path,
            "--pdk-manifest=" + pdk_info.manifest.path,
            "--config=" + config.path,
            "--klayout=" + klayout.executable.path,
            "--magic=" + magic.executable.path,
            "--gds=" + ctx.outputs.gds.path,
            "--removed=" + fill_removed.path,
        ],
        inputs = depset(direct_inputs, transitive = [fill_tool.files]),
        outputs = [ctx.outputs.gds, fill_removed],
        use_default_shell_env = True,
        mnemonic = fill_tool.mnemonic,
        progress_message = fill_tool.progress_message or "Filling the layout of %{label} with its PDK's fill",
    )

def _fill_mirrored(ctx, pdk_info, fill_tool, drawn, fill_mirrored):
    """Counts the top cell's own fill when mirrored across the middle.

    Runs in its own action (`LedareFillMirrored`), separate from `_fill` and
    consumed only by sign-off (and the `fill_mirrored` output group). If the
    axis-only comparison run fails, the program still succeeds and writes the
    top cell's actual counts beside `comparison_error`, so a measurement
    failure can never block the filled GDS or any downstream check (DRC, LVS,
    sign-off). For layouts whose top cell doesn't mirror fill across the
    middle, writes an empty record without running any generator.
    """
    klayout = fill_tool.tools["klayout"]
    magic = fill_tool.tools["magic"]
    config = _require_fill_config(ctx, fill_tool)
    direct_inputs = [drawn, ctx.outputs.gds, ctx.outputs.cells, ctx.outputs.circuit, pdk_info.manifest, pdk_info.descriptor, config]
    if pdk_info.root != None:
        direct_inputs.append(pdk_info.root)
    ctx.actions.run(
        executable = fill_tool.mirrored_program,
        tools = [klayout, magic],
        arguments = [
            "--drawn=" + drawn.path,
            "--filled=" + ctx.outputs.gds.path,
            "--cells=" + ctx.outputs.cells.path,
            "--circuit=" + ctx.outputs.circuit.path,
            "--pdk-manifest=" + pdk_info.manifest.path,
            "--config=" + config.path,
            "--klayout=" + klayout.executable.path,
            "--magic=" + magic.executable.path,
            "--mirrored=" + fill_mirrored.path,
        ],
        inputs = depset(direct_inputs, transitive = [fill_tool.files]),
        outputs = [fill_mirrored],
        use_default_shell_env = True,
        mnemonic = fill_tool.mirrored_mnemonic,
        progress_message = fill_tool.mirrored_progress_message or "Counting mirrored-across-middle fill of %{label}",
    )

# The layout of `block` on `pdk`, `name_<pdk>_layout`, drawn at its
# parameters there by the framework's actions from its stick diagram
# (`_stick_actions`) or its procedural layout (`_script_actions`), all of
# which it reads from the block's LedareBlockInfo: its GDS, its cells, its
# golden test's Drawing, LVS's netlist and its circuit. A parent's layout
# actions, a diagram's or a script's rows' step and drawing, are given its
# children's cells, which their own layout actions drew, and place them by
# their modules (child_cells.py), never drawing them again: the
# LedareBlockInfo's `children` has them. The GDS is the drawn layout filled
# by a second action with the PDK's own fill, and its box marked so that a
# chip's fill keeps off it (toolbox/fill/fill_main.rs), which every check
# reads. Its outputs are named by the macro that makes it, so that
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
        "checked_interface": attr.bool(),
        "circuit": attr.output(mandatory = True),
        "drawing": attr.output(mandatory = True),
        "gds": attr.output(mandatory = True),
        "interface_declarations": attr.label(allow_single_file = [".binpb"]),
        "interface_identity": attr.output(),
        # The block's parameters on the process in binary, its circuit from
        # its schematic alone with its nets' images, and the PDK's
        # descriptor in binary: what the actions that draw a block from its
        # stick diagram or its procedural layout read of the variant, as
        # Stick's programs and the host read it.
        "parameters_binary": attr.label(allow_single_file = [".binpb"]),
        "pdk": attr.string(mandatory = True),
        "physical_interface": attr.output(),
        "schematic_circuit": attr.label(),
        # The drawing program, which draws a block and each of its subcells
        # from a stick diagram or a procedural layout (_stick_actions,
        # _script_actions).
        "_draw": attr.label(default = "//ledare/layout/draw:draw", executable = True, cfg = "exec"),
        # Stick's programs and the actions' own (_stick_actions).
        "_pdk_descriptors": attr.label(default = "//ledare/layout/stick/frontend:pdk_descriptors", allow_single_file = True),
        "_physical_interface_tool": attr.label(default = "//ledare/layout/model:physical_interface_tool", executable = True, cfg = "exec"),
        "_place_rows": attr.label(default = "//ledare/layout/rows:place_rows", executable = True, cfg = "exec"),
        # The procedural layouts' host (_script_actions).
        "_script_layout": attr.label(default = "//ledare/layout/procedural:script_layout", executable = True, cfg = "exec"),
        "_stick_declarations": attr.label(default = "//ledare/layout/stick:stick_declarations", executable = True, cfg = "exec"),
        "_stick_expand": attr.label(default = "//ledare/layout/stick:stick_expand", executable = True, cfg = "exec"),
        # The declarations and expansion steps, Stick's front end and
        # expansion run on stick_layout's line (_stick_actions).
        "_stick_steps": attr.label(default = "//ledare/layout/stick:stick_steps", executable = True, cfg = "exec"),
        # What writes each subcell's drawing's line, for a test of a
        # drawer's lines (`_written_line`).
        "_written_line": attr.label(default = "//ledare/layout/draw:written_line", executable = True, cfg = "exec"),
    },
)

def drc_actions(ctx, layout, name, report, files, runner, adapter, decks, mnemonic, progress_message, adapter_mnemonic, adapter_progress_message, memory = 512):
    """Declares DRC of a layout: the DRC package's run and its adapting.

    Two actions. The run of the decks, its top the GDS's one, writes the package's report
    and its native databases, `<name>_run.binpb` and `<name>_run_files`,
    which the adapting step reads with the cells, writing Ledare's report,
    `report`, and the decks' files as Ledare names them, `files`. The run
    reads `decks` (`DrcConfigInfo`) and none of the tool's judge-only
    configuration: what a deck's rules mean is its judge's.

    Args:
      ctx: The rule's context.
      layout: The layout's LedareLayoutInfo, of which the run reads its GDS,
        and the adapting its cells.
      name: The run's outputs' prefix in the package.
      report: The File of Ledare's DrcReport.
      files: The directory File of the decks' files as Ledare names them.
      runner: The DRC package's check, a FilesToRunProvider.
      adapter: Ledare's adapter, a FilesToRunProvider.
      decks: The PDK's DRC deck configuration (`DrcConfigInfo`).
      mnemonic: The run's mnemonic.
      progress_message: The run's progress message.
      adapter_mnemonic: The adapting's mnemonic.
      adapter_progress_message: The adapting's progress message.
      memory: What the run reserves, in MB (`single_cpu_action`).
    """
    run = ctx.actions.declare_file(name + "_run.binpb")
    run_files = ctx.actions.declare_directory(name + "_run_files")
    args = [
        "--config=" + decks.decks.path,
        "--gds=" + layout.gds.path,
        "--report=" + run.path,
        "--files=" + run_files.path,
    ]
    direct_inputs = [layout.gds, decks.decks]
    if decks.output_kinds != None:
        args.append("--output-kinds=" + decks.output_kinds.path)
        direct_inputs.append(decks.output_kinds)
    if decks.pdk_root:
        args.append("--pdk-root=" + decks.pdk_root)
    if decks.package_root:
        args.append("--package-root=" + decks.package_root)
    single_cpu_action(
        ctx,
        runner = runner,
        args = args,
        inputs = depset(direct_inputs, transitive = [decks.own_decks, decks.pdk_files]),
        outputs = [run, run_files],
        use_default_shell_env = True,
        mnemonic = mnemonic,
        progress_message = progress_message,
        memory = memory,
    )

    # An edit of the adapter (drc_adapt, adapter.rs) reruns this step alone.
    single_cpu_action(
        ctx,
        runner = adapter,
        args = [
            "--report=" + run.path,
            "--cells=" + layout.cells.path,
            "--drc=" + report.path,
            "--run-files=" + run_files.path,
            "--files=" + files.path,
        ],
        inputs = [run, run_files, layout.cells],
        outputs = [report, files],
        mnemonic = adapter_mnemonic,
        progress_message = adapter_progress_message,
    )

def _layout_drc_impl(ctx):
    layout = ctx.attr.layout[LedareLayoutInfo]
    tool = ctx.attr.tool[PdkCheckToolInfo]
    if tool.shape != "drc":
        fail("%s: `tool` %s has shape %r, expected \"drc\"" % (ctx.label, tool.label, tool.shape))
    report = ctx.outputs.report
    files = ctx.actions.declare_directory(ctx.attr.files)
    drc_actions(
        ctx,
        layout,
        ctx.label.name,
        report,
        files,
        runner = tool.program,
        adapter = tool.adapter,
        decks = tool.decks,
        mnemonic = tool.mnemonic,
        progress_message = tool.progress_message,
        adapter_mnemonic = tool.adapter_mnemonic,
        adapter_progress_message = tool.adapter_progress_message,
        memory = tool.memory_mb or 512,
    )
    return [
        DefaultInfo(
            files = depset([report, files]),
            data_runfiles = ctx.runfiles(files = [report, files]),
        ),
        LedareDrcInfo(files = files, report = report),
    ]

# DRC of a layout that no block draws, a test's fixture's
# (ledare/signoff/drc's `variants_fixture_layout`), with the DRC tool passed
# in `tool`: DRC's two actions (`drc_actions`), the runner's run of `tool.decks`,
# and the adapting of its report for Ledare, which writes the report whether
# or not the layout passes; the run fails, with the decks' logs, where a deck
# does. A block's DRC is a run of its sign-off reports (`signoff_reports`,
# ledare/signoff_reports.bzl), of the same two actions. On one CPU, as
# Ledare's actions are, KLayout's deck on one thread.
layout_drc = rule(
    implementation = _layout_drc_impl,
    attrs = {
        # The name of the directory of what it keeps of the decks' files, in
        # the package.
        "files": attr.string(mandatory = True),
        # The layout's LedareLayoutInfo.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        "report": attr.output(mandatory = True),
        # The configured DRC tool (`drc_tool`, `shape = "drc"`).
        "tool": attr.label(mandatory = True, providers = [PdkCheckToolInfo]),
    },
)

def _layout_lvs_impl(ctx):
    layout = ctx.attr.layout[LedareLayoutInfo]
    pdk_info = layout.pdk_info
    lvs_tool = _require_layout_tool(ctx, pdk_info, "lvs")
    if pdk_info.root == None:
        fail("%s: PDK %s (%s) names no `root`, the PDK_ROOT marker under which its LVS tool's configuration names its files" % (
            ctx.label,
            pdk_info.name,
            pdk_info.label,
        ))
    magic = lvs_tool.tools["magic"]
    netgen = lvs_tool.tools["netgen"]

    # `ledare_layout_tool` holds an LVS tool to one file of configuration.
    config = lvs_tool.config.to_list()[0]

    # `ledare_layout_tool` holds an LVS tool to the PDK's cards' facts, whose
    # cards and unit of length its programs read, a PDK's SPICE simulator's
    # or none.
    spice_card_format = lvs_tool.spice_card_format
    spice = ctx.outputs.spice
    report = ctx.outputs.report
    netgen_report = ctx.outputs.netgen_report
    _reference_netlist(ctx, pdk_info.descriptor, spice_card_format, layout.drawn_circuit, spice, lvs_tool)
    ctx.actions.run(
        executable = lvs_tool.program,
        tools = [magic, netgen],
        arguments = [
            "report",
            "--gds=" + layout.gds.path,
            "--spice=" + spice.path,
            "--descriptor=" + pdk_info.descriptor.path,
            "--spice-card-format=" + spice_card_format.path,
            "--pdk-root=" + pdk_info.root.dirname,
            "--config=" + config.path,
            "--magic=" + magic.executable.path,
            "--netgen=" + netgen.executable.path,
            "--report=" + report.path,
            "--netgen_report=" + netgen_report.path,
        ],
        inputs = depset(
            [layout.gds, spice, pdk_info.descriptor, spice_card_format, pdk_info.root, config],
            transitive = [lvs_tool.files],
        ),
        outputs = [report, netgen_report],
        use_default_shell_env = True,
        mnemonic = lvs_tool.mnemonic,
        progress_message = lvs_tool.progress_message or "Comparing the layout of %{label} with its schematic",
    )
    return [
        DefaultInfo(
            files = depset([report, netgen_report, spice]),
            data_runfiles = ctx.runfiles(files = [report, netgen_report, spice]),
        ),
        LedareLvsInfo(netgen_report = netgen_report, report = report, spice = spice),
    ]

# LVS of a layout against its schematic, `name_<pdk>_lvs_report`, running the
# PDK's `lvs` layout tool (`PdkInfo.lvs`) as two build actions — writing the
# reference netlist from the layout's drawn circuit and comparing the layout
# with it — rather than a test, so that the spec check after layout can depend
# on its report.
layout_lvs = rule(
    implementation = _layout_lvs_impl,
    attrs = {
        # The layout's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        "netgen_report": attr.output(mandatory = True),
        "report": attr.output(mandatory = True),
        "spice": attr.output(mandatory = True),
    },
)

def _layout_extraction_impl(ctx):
    layout = ctx.attr.layout[LedareLayoutInfo]
    pdk_info = layout.pdk_info
    extraction_tool = _require_layout_tool(ctx, pdk_info, "extraction")
    if pdk_info.root == None:
        fail("%s: PDK %s (%s) names no `root`, the PDK_ROOT marker under which its extraction tool's configuration names its files" % (
            ctx.label,
            pdk_info.name,
            pdk_info.label,
        ))
    magic = extraction_tool.tools["magic"]

    # `ledare_layout_tool` holds an extraction tool to one file of
    # configuration.
    config = extraction_tool.config.to_list()[0]

    # And an extraction tool to the PDK's cards' facts, by which it reads
    # Magic's netlist, in whose unit of length the netlist is.
    spice_card_format = extraction_tool.spice_card_format
    extraction = ctx.outputs.extraction
    ctx.actions.run(
        executable = extraction_tool.program,
        tools = [magic],
        arguments = [
            "--gds=" + layout.gds.path,
            "--cells=" + layout.cells.path,
            "--circuit=" + layout.circuit.path,
            "--descriptor=" + pdk_info.descriptor.path,
            "--spice-card-format=" + spice_card_format.path,
            "--pdk-root=" + pdk_info.root.dirname,
            "--config=" + config.path,
            "--magic=" + magic.executable.path,
            "--extraction=" + extraction.path,
        ],
        inputs = depset(
            [layout.gds, layout.cells, layout.circuit, pdk_info.descriptor, spice_card_format, pdk_info.root, config],
            transitive = [extraction_tool.files],
        ),
        outputs = [extraction],
        use_default_shell_env = True,
        mnemonic = extraction_tool.mnemonic,
        progress_message = extraction_tool.progress_message or "Extracting the layout of %{label}",
    )
    return [
        DefaultInfo(files = depset([extraction]), data_runfiles = ctx.runfiles(files = [extraction])),
        LedareExtractionInfo(extraction = extraction, layout = layout),
        OutputGroupInfo(extraction = depset([extraction])),
    ]

# The netlist extracted from a layout, with parasitic capacitances and wire
# resistance, and with the schematic's net names, `name_<pdk>_extraction`,
# running the PDK's `extraction` layout tool (`PdkInfo.extraction`) with its
# configuration, as LedareExtractionInfo with the layout that it is of: the
# extraction's typed result, `extraction`, the target's file
# (`name_<pdk>_extraction.binpb`), also in the output group `extraction`. No
# SPICE text: a block of it is a module of its cards. It runs at the same
# time as LVS.
layout_extraction = rule(
    implementation = _layout_extraction_impl,
    attrs = {
        "extraction": attr.output(mandatory = True),
        # The layout's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
    },
)

def _layout_gds_impl(ctx):
    layout = ctx.attr.layout[LedareLayoutInfo]
    if ctx.attr.unfinished_exceptions:
        fail("%s is unfinished on %s: its exceptions file, %s, lists what a foundry or its use rejects, so its layout can't be used until that is fixed" % (
            layout.block,
            layout.pdk,
            ctx.attr.unfinished_exceptions,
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
    # cells, for the layout actions of the blocks that place it. Forward any
    # `_validation` outputs (such as exceptions extraction) so building the
    # GDS still validates the block's exceptions without adding them to any
    # measurement action's inputs.
    validations = [
        target[OutputGroupInfo]._validation
        for target in ctx.attr.validations
        if OutputGroupInfo in target and hasattr(target[OutputGroupInfo], "_validation")
    ]
    providers = [
        DefaultInfo(
            files = depset([layout.gds]),
            data_runfiles = ctx.runfiles(files = [layout.gds]),
        ),
        LedareCellsInfo(
            block = layout.block,
            cells = layout.cells,
            interface_identity = layout.interface_identity,
            label = layout.label,
            pdk = layout.pdk,
            physical_interface = layout.physical_interface,
        ),
    ]
    if validations:
        providers.append(OutputGroupInfo(_validation = depset(transitive = validations)))
    return providers

# The layout's GDS for use outside the block's package, `name_<pdk>_gds`,
# whose other layout targets are private, and its cells, LedareCellsInfo,
# which a parent's layout action places. With `unfinished_exceptions`, the
# exceptions file of a target that declares itself unfinished on the process,
# or `without_spec`, for a block without a spec, which nothing can judge, or
# `unsimulated`, the kinds of simulation that its spec checks leave out
# (`gradients`, `monte_carlo`), it fails to build, saying why, when anything
# that is built depends on it; tag it "manual" then, so that `//...` skips it.
layout_gds = rule(
    implementation = _layout_gds_impl,
    attrs = {
        # The layout's `name_<pdk>_layout`.
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        "unfinished_exceptions": attr.string(),
        "unsimulated": attr.string_list(),
        # Targets whose `_validation` output group (e.g. `name_exceptions_extract`)
        # must pass whenever this GDS is built.
        "validations": attr.label_list(),
        "without_spec": attr.bool(),
    },
)

def _layout_view_impl(ctx):
    layout = ctx.attr.layout[LedareLayoutInfo]
    view = ctx.attr.layout[LedareLayoutViewInfo]
    pdk_info = layout.pdk_info
    lyp = pdk_info.layer_properties_file
    html = ctx.outputs.html
    summary = ctx.outputs.summary
    title = view.block.rpartition(":")[2] or view.block
    probe_group = "%s@%s" % (view.block, view.pdk) if view.pdk else view.block
    mask_only = ctx.attr.mask_only or view.expanded == None
    args = [
        "--circuit=" + view.circuit.path,
        "--cells=" + view.cells.path,
        "--gds=" + view.gds.path,
        "--pdk-descriptor=" + pdk_info.descriptor.path,
        "--title=" + title,
        "--pdk=" + view.pdk,
        "--probe-group=" + probe_group,
        "--output=" + html.path,
    ]
    inputs = [
        view.circuit,
        view.cells,
        view.gds,
        pdk_info.descriptor,
    ]
    if lyp != None:
        args.append("--layer-properties=" + lyp.path)
        inputs.append(lyp)
    outputs = [html]
    if summary != None:
        args.append("--summary=" + summary.path)
        outputs.append(summary)
    if mask_only:
        args.append("--mask-only")
        mnemonic = "LedareGdsView"
        progress = "Rendering the Mask GDS view of %{label}"
    else:
        args += [
            "--expanded=" + view.expanded.path,
            "--rows=" + view.rows.path,
            "--lowered-rows=" + view.lowered_rows.path,
            "--drawn=" + view.drawn.path,
            "--declarations=" + view.declarations.path,
            "--rows-statements=" + view.rows_statements.path,
            "--source=" + view.source.path,
        ]
        inputs += [
            view.expanded,
            view.rows,
            view.lowered_rows,
            view.drawn,
            view.declarations,
            view.rows_statements,
            view.source,
        ]

        # Pass the unvalidated candidate interface, report, and private drawing
        # bindings (never the validated published `physical_interface`) so the
        # viewer remains independent of interface publication validation.
        if view.interface_candidate != None:
            args.append("--physical-interface=" + view.interface_candidate.path)
            inputs.append(view.interface_candidate)
        if layout.drawing_bindings != None:
            args.append("--drawing-bindings=" + layout.drawing_bindings.path)
            inputs.append(layout.drawing_bindings)
        if view.interface_report != None:
            args.append("--interface-report=" + view.interface_report.path)
            inputs.append(view.interface_report)
        for child_name, child_iface in sorted(view.child_interfaces.items()):
            args.append("--child-interface=%s|%s" % (child_name, child_iface.path))
            inputs.append(child_iface)
        mnemonic = "LedareLayoutView"
        progress = "Rendering the interactive layout view of %{label}"
    ctx.actions.run(
        executable = ctx.attr._layout_view[DefaultInfo].files_to_run,
        arguments = args,
        inputs = inputs,
        outputs = outputs,
        mnemonic = mnemonic,
        progress_message = progress,
    )

    # The view alone, for a page that holds it (a spec view's "Layout" tab or
    # a composed tab view), in the `fragment` output group: an action of its
    # own, which runs only where a build asks for it, and leaves the page's
    # alone. The compact Mask-only GDS view (`mask_only = True`, embedded in a
    # spec view's table row) uses `_GDS_FRAGMENT_HEIGHT`; the full interactive
    # layout view (`name_<pdk>_view`) keeps `layout_view`'s default height so
    # its toolbar, inspector, canvas, and sidebar are not cramped.
    fragment = ctx.actions.declare_file(ctx.label.name + "_fragment.html")
    ctx.actions.run(
        executable = ctx.attr._layout_view[DefaultInfo].files_to_run,
        arguments = [
            arg
            for arg in args
            if not arg.startswith("--output=") and not arg.startswith("--summary=")
        ] + [
            "--fragment",
        ] + (["--height=%d" % _GDS_FRAGMENT_HEIGHT] if ctx.attr.mask_only else []) + [
            "--output=" + fragment.path,
        ],
        inputs = inputs,
        outputs = [fragment],
        mnemonic = mnemonic + "Fragment",
        progress_message = progress + " as a fragment",
    )
    groups = {"fragment": depset([fragment])}
    if summary != None:
        groups["summary"] = depset([summary])
    return [
        DefaultInfo(files = depset([html]), data_runfiles = ctx.runfiles(files = [html])),
        OutputGroupInfo(**groups),
    ]

# The height of a Mask-only GDS view's fragment (`mask_only = True`), in CSS
# pixels, as a spec view's "Layout" tab holds it.
_GDS_FRAGMENT_HEIGHT = 480

# Interactive layout view (`name_<pdk>_view` and `name_<pdk>_gds_view`,
# docs/proposals/done/routing_view.md): one self-contained HTML page drawn on
# Canvas 2D with KLayout layer styles. In full mode (`mask_only = False` on a
# stick diagram or procedural layout), shows Logical, Proportional, and Mask
# modes together with statements, devices, nets, and lowering choices (plus an
# optional plain-text summary in the `summary` output group). With
# `mask_only = True` (or on a block without routing IR), renders the Mask-only
# GDS view with KLayout `.lyp` groups, Devices, and Nets. Its `fragment`
# output group holds the view alone, for a page that holds it, which a
# block's spec views take of its `name_<pdk>_gds_view`. Tagged "manual" by
# `_layout_targets`.
layout_view = rule(
    implementation = _layout_view_impl,
    attrs = {
        "html": attr.output(mandatory = True),
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo, LedareLayoutViewInfo]),
        "mask_only": attr.bool(default = False),
        "summary": attr.output(),
        "_layout_view": attr.label(
            default = "//ledare/view/layout:layout_view",
            executable = True,
            cfg = "exec",
        ),
    },
)

def _layout_output_files_impl(ctx):
    files = ctx.attr.layout[OutputGroupInfo][ctx.attr.output_group]
    return [
        DefaultInfo(
            files = files,
            runfiles = ctx.runfiles(transitive_files = files),
        ),
    ]

# Exposes a single output group of `block_layout` (such as
# `interface_candidate` or `interface_report`) as both default files and
# runfiles WITHOUT forwarding `block_layout`'s default runfiles. Built-in
# `filegroup(output_group = ...)` forwards `srcs`'s `data_runfiles`, which
# would otherwise pull `LedarePhysicalInterfaceValidate` outputs into any
# inspection consumer or test that lists the report in `data`.
layout_output_files = rule(
    implementation = _layout_output_files_impl,
    attrs = {
        "layout": attr.label(mandatory = True, providers = [LedareLayoutInfo]),
        "output_group": attr.string(mandatory = True),
    },
)
