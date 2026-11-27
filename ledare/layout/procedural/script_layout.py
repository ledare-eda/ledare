"""A block's procedural layout drawn: the drawing step's script mode, which
the build's drawing action calls, and the two steps run in a tool's or a
test's process (proposals/done/procedural_layouts.md, step 4;
decisions/routing.md, "A block's procedural layout is drawn by two
build actions, ..." and "A tool that draws a diagram block at parameters
that no target declares runs the same steps in its process, ...").

A leaf block's BUILD names its procedural layout, a Starlark script
(`ledare_block(layout = "<block>.stk.star")`), and the build draws each
declared variant on each of its PDKs in two actions (ledare/layout/
layout.bzl, `_script_actions`): the host's, `script_layout`, a program of
Rust's, which evaluates the script in the variant and writes the rows'
declarations, the statements that they draw by, the rows placed and the
`Expanded`; and the drawing, the drawing program's (ledare/layout/draw),
given `--script=` in place of `--diagram=`, which draws as the script mode
here draws (`drawn_from`, `drawn_on`), which its Python reference calls
(ledare/layout/draw/draw_reference.py): it places the rows again
(`placed`), fails where they differ from the host's, and draws them by
diagram.py's `draw`, which states the statements in one call, lowers the
graph once and finishes, as for a diagram.

A script's rows of cells place the blocks that its schematic places, as a
diagram's do (procedural_layouts.md, "Rows of cells"): both steps are given
the cells that the children's own layout actions drew, the host to place
the rows, as Stick's rows step is, and the drawing to place the cells
again and draw the pins that the script passes through, its meets' check
and its fill's exclusions, by diagram.py's `draw`, as for a diagram.

A tool or a test that draws the block at parameters that no target
declares, as a sweep does, or a child of a Python parent there, runs the
same two steps in its process, the host as a process of its own, through
`ScriptLayout`, which the build names to it by a reference, `script:`
(`ScriptLayout.of`, ledare/layout/references.py), given the children's
cells drawn first, as a diagram's `DiagramLayout` is.

A script with subcells (procedural_layouts.md, "Subcells") is drawn so too,
as diagram.py's `drawn_with_subcells` draws a diagram's: the host's plan
first, which writes each subcell's part at its level; then each level, the
deepest first, each subcell's host run and drawing, on a `Layout` of the
block's whole circuit masked by its part; then the block's own layout,
given level 1's parts and cells (`drawn_with_subcells`); as the build draws
them, the plan an action, each level a `map_directory` template of the
diagram's, which runs each subcell's host run and drawing, and the block's
two actions given level 1's parts and cells (ledare/layout/layout.bzl,
`_script_actions`, `_subcells_level`). The drawing step's script mode draws
each (`drawn_from`), given a subcell's part or the block's subcells.
"""

from __future__ import annotations

import subprocess
import tempfile
from collections.abc import Callable, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from google.protobuf import text_format
from google.protobuf.message import Message

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, from_library
from ledare.layout.child_cells import ChildCells
from ledare.layout.errors import LayoutError
from ledare.layout.layout import Layout, NativeRows
from ledare.layout.model import part_pb2
from ledare.layout.routing.lowered import DrawnGraph
from ledare.layout.rows import placement_pb2
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.rows.placed_pb2 import Rows
from ledare.layout.statements_messages import statement_of_message
from ledare.layout.statements_pb2 import Statements
from ledare.layout.stick import diagram
from ledare.layout.stick.expansion import expansion_pb2
from ledare.pdk import pdk_pb2
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block, Generator


class ScriptError(LayoutError):
    """A procedural layout that its host refuses in a variant: its errors at
    the script's places, as the host prints them (`diagnostics`), each with
    its line, carets and callers."""

    def __init__(self, block: str, diagnostics: str) -> None:
        self.diagnostics = diagnostics
        super().__init__(
            f"{block}: its procedural layout fails in the variant:\n"
            f"{diagnostics.rstrip()}"
        )


@dataclass(frozen=True)
class Outputs:
    """What the host wrote of a variant that the drawing reads, by their
    paths: the rows' declarations, the statements that they draw by, the
    rows placed and the `Expanded`, in binary."""

    declarations: Path
    statements: Path
    rows: Path
    expanded: Path

    def read(self) -> Written:
        """The outputs, read as their messages."""
        return Written(
            Declarations.FromString(self.declarations.read_bytes()),
            Statements.FromString(self.statements.read_bytes()),
            Rows.FromString(self.rows.read_bytes()),
            expansion_pb2.Expanded.FromString(self.expanded.read_bytes()),
        )


@dataclass(frozen=True)
class Written:
    """What the host wrote of a variant, read (`Outputs.read`): the rows'
    declarations, the statements that they draw by, the rows placed and
    the `Expanded`."""

    declarations: Declarations
    statements: Statements
    rows: Rows
    expanded: expansion_pb2.Expanded


@dataclass(frozen=True)
class Drawn:
    """A procedural layout drawn from what the host wrote of it: the layout,
    finished; the host's `Expanded`, whose graph the drawing lowered; and
    what the lowering drew (`DrawnGraph`), each shape by its thing's name,
    with the rows that it drew on, which a tool or a test that inspects the
    routes reads, as the double tail's inspection does."""

    layout: Layout
    expanded: expansion_pb2.Expanded
    lowered: DrawnGraph


def name_of(script: diagram.Diagram) -> str:
    """The path that the host names `script` by in its errors, as the
    build's action names it, the script's in the source tree: its block's
    package and its file's name, `blocks/x/x.stk.star`, wherever a tool
    finds it."""
    package = script.block.partition("//")[2].partition(":")[0]
    return f"{package}/{script.name}" if package else script.name


def evaluated(
    host: Path,
    script: diagram.Diagram,
    variant: diagram.Variant,
    work: Path,
    children: ChildCells | None = None,
    cut: Sequence[str] = (),
) -> Outputs:
    """`script`, a procedural layout's (`script.script`), evaluated in
    `variant` by `host`, the host's program, `script_layout`, as the build's
    action runs it, given the cells of `children`, which its rows of cells
    place, each written into `work` for its `--cells`, its outputs written
    into `work`: a ScriptError with the script's errors at their places
    where the host refuses it (exit 1), a RuntimeError where its inputs
    don't read (exit 2). `cut` are the host's flags of the cut that the run
    draws, of a script with subcells: a subcell's `--part` and its
    `--callee`s, or the block's `--subcells` and `--subcell-cells`, with the
    block's `--subcell-depth` (script_layout.rs)."""
    outputs = Outputs(
        work / "declarations.binpb",
        work / "rows_statements.binpb",
        work / "rows.binpb",
        work / "expanded.binpb",
    )
    _hosted(
        host,
        script,
        variant,
        work,
        children,
        [
            f"--declarations={outputs.declarations}",
            f"--rows-statements={outputs.statements}",
            f"--rows={outputs.rows}",
            f"--expanded={outputs.expanded}",
            f"--text={work / 'outputs.txt'}",
            *cut,
        ],
    )
    return outputs


def planned(
    host: Path,
    script: diagram.Diagram,
    variant: diagram.Variant,
    work: Path,
    directory: Path,
    subcell_depth: int,
    parts: Path | None = None,
) -> None:
    """The plan of `script`'s subcells in `variant` written into
    `directory` by `host` (`--plan`), at the block's `subcell_depth`, as
    Stick's front end writes a diagram's: each subcell's part and its calls,
    `level_<k>/<subcell>/part.binpb` and `call.<callee>`, none for a script
    without subcells (procedural_layouts.md, "Subcells"); and level 1's
    parts apart into `parts`, where given (`--parts`), as the build's plan
    writes them for the block's own steps. A ScriptError where the host
    refuses its call tree, as `evaluated`."""
    _hosted(
        host,
        script,
        variant,
        work,
        None,
        [
            f"--plan={directory}",
            f"--subcell-depth={subcell_depth}",
            *([f"--parts={parts}"] if parts is not None else []),
        ],
    )


def _hosted(
    host: Path,
    script: diagram.Diagram,
    variant: diagram.Variant,
    work: Path,
    children: ChildCells | None,
    flags: Sequence[str],
) -> None:
    """`host` run on `script` in `variant`, as `evaluated` runs it, with
    `flags` after the inputs: the parameters as text and each child's cells
    written into `work`, a ScriptError at exit 1 and a RuntimeError at
    exit 2."""
    parameters_text = work / "parameters.txtpb"
    message = diagram.parameters_of(
        script.descriptors, variant.message, variant.parameters.read_bytes()
    )
    # The header that names the message, as the build writes it at the head
    # of every block's parameters, which the host reads the message's name
    # from, and the parameters as text, as they are in binary.
    parameters_text.write_text(
        f"# proto-message: {variant.message}\n" + text_format.MessageToString(message)
    )
    cells: list[str] = []
    for k, child in enumerate(children or ()):
        path = work / f"child_{k}_cells.binpb"
        path.write_bytes(child.library.SerializeToString(deterministic=True))
        cells.append(f"--cells={path}")
    ran = subprocess.run(
        [
            str(host),
            f"--script={script.path}",
            f"--name={name_of(script)}",
            f"--descriptors={script.descriptors}",
            f"--parameters-text={parameters_text}",
            f"--parameters={variant.parameters}",
            f"--circuit={variant.circuit}",
            f"--pdk-descriptor={variant.descriptor}",
            *flags,
            *cells,
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if ran.returncode == 1:
        raise ScriptError(script.block, ran.stdout)
    if ran.returncode:
        raise RuntimeError(f"{host.name} on {script.path}: {ran.stderr}")


def placed(
    layout: Layout,
    parameters: Message,
    declared: Declarations,
    statements: Statements,
    block: str,
    subcell: str = "",
) -> NativeRows:
    """The rows that the host declared, `declared`, placed on `layout` as
    `Layout.place_declarations` places them, after the statements that the
    host wrote for the rows, `statements`, stated in one call: the
    parameters' single cuts and matched devices' least enclosures, which
    the host stated before the script ran, and the script's statements that
    the rows draw by.
    The drawing step's script mode of diagram.py's `place`, which refuses
    a diagram's parameters' single cuts and states their least enclosures
    itself. Parameters that state their pins' places in two fields are a
    LayoutError, as there (`stated_pins`), but of a subcell's own drawing
    (`Layout.part`), whose pins stand at no edge of the block's, and the
    rows' errors one that names the script's line, from the declarations'
    sources, and the subcell `subcell`, by its function's name, where they
    are its rows."""
    if layout.part is None:
        diagram.stated_pins(parameters, block)
    try:
        layout.state(*(statement_of_message(m) for m in statements.statements))
        return layout.place_declarations(declared)
    except ValueError as error:
        of = f"'s subcell {subcell}" if subcell else ""
        raise LayoutError(
            f"{block}: the rows that its procedural layout{of} declares can't be "
            f"placed:\n{str(error).rstrip()}"
        ) from error


def drawn_on(
    layout: Layout,
    parameters: Message,
    script: diagram.Diagram,
    outputs: Outputs,
    subcell: str = "",
) -> Drawn:
    """`layout` drawn from what the host wrote of `script`, `outputs`, at
    `parameters`: the drawing step's script mode, its rows placed again
    (`placed`), which fails where they differ from the host's, a fault of
    Ledare's, as the two place them through the same Rust, and then drawn
    by diagram.py's `draw`, as a diagram's expansion is, its statements
    stated in one call and a conflict of the lowering's located at the
    script's places with their callers; with the `Expanded` and what the
    lowering drew. Of a subcell's own drawing, `layout` is of the block's
    whole circuit masked by its part (`Layout.part`), its subcell
    `subcell`, whose things the script's own lines place, as the script's
    file holds every function."""
    native = placed(
        layout,
        parameters,
        Declarations.FromString(outputs.declarations.read_bytes()),
        Statements.FromString(outputs.statements.read_bytes()),
        script.block,
        subcell,
    )
    if diagram.rows_of(native) != outputs.rows.read_bytes():
        raise RuntimeError(
            f"{script.block}: the rows that the host placed ({outputs.rows}) "
            "differ from those placed again: the two place them through the "
            "same Rust, so this is a fault of Ledare's"
        )
    expanded = expansion_pb2.Expanded.FromString(outputs.expanded.read_bytes())
    lowered = diagram.draw(layout, parameters, native, expanded, script)
    return Drawn(layout, expanded, lowered)


def drawn_all_from(
    script: diagram.Diagram,
    parameters_text: Path,
    parameters: Path,
    circuit: Path,
    pdk_descriptor: Path,
    outputs: Outputs,
    children: ChildCells | None = None,
    subcells: Sequence[placement_pb2.Subcell] = (),
    part: part_pb2.Part | None = None,
) -> Drawn:
    """As `drawn_from`, returning `Drawn` (the layout, `Expanded`, and
    `DrawnGraph`) so callers such as draw_reference.py's `draw` can snapshot the
    lowering's `Drawn` and lowered `Rows` without rerunning the lowering."""
    message = diagram.message_of(parameters_text.read_text(), str(parameters_text))
    decoded = diagram.parameters_of(
        script.descriptors, message, parameters.read_bytes()
    )
    pdk = Pdk(pdk_pb2.Pdk.FromString(pdk_descriptor.read_bytes()))
    package = circuit_pb2.Package.FromString(circuit.read_bytes())
    layout = Layout(Block.of_package(package), pdk, children, subcells, part=part)
    subcell = part.name if part is not None else ""
    return drawn_on(layout, decoded, script, outputs, subcell)


def drawn_from(
    script: diagram.Diagram,
    parameters_text: Path,
    parameters: Path,
    circuit: Path,
    pdk_descriptor: Path,
    outputs: Outputs,
    children: ChildCells | None = None,
    subcells: Sequence[placement_pb2.Subcell] = (),
    part: part_pb2.Part | None = None,
) -> Layout:
    """The layout drawn from `script` as the build's drawing action draws
    it (`draw --script=`): of the variant's circuit, `circuit`,
    each instance's block its module's (`Block.of_package`), on its PDK's
    descriptor, `pdk_descriptor`, at its parameters in binary,
    `parameters`, decoded by the descriptors of the block's protos as the
    message that their text's header names (`parameters_text`), given the
    cells of `children`, which its rows of cells place, as a diagram's
    drawing is, from what the host wrote, `outputs` (`drawn_on`). A script
    with subcells is drawn so too, as a diagram's drawing step draws its
    derived sources (draw/draw_reference.py): the block's own layout given the
    subcells that it places, `subcells`, their parts and cells; and a
    subcell's own drawing given its part, `part`, a cut of the block's whole
    circuit (`Layout.part`), and the subcells that it places, `subcells`,
    its things named by its function's name."""
    return drawn_all_from(
        script,
        parameters_text,
        parameters,
        circuit,
        pdk_descriptor,
        outputs,
        children,
        subcells,
        part,
    ).layout


def drawn_with_subcells(
    host: Path,
    script: diagram.Diagram,
    variant: diagram.Variant,
    block: Block,
    pdk: Pdk,
    children: ChildCells | None,
    parameters: Message,
    work: Path,
    subcell_depth: int = 1,
) -> Drawn:
    """The layout of `block` on `pdk` drawn from `script` in `variant`,
    given `children`, in `work`, its subcells among it (procedural_layouts.md,
    "Subcells"), as diagram.py's `drawn_with_subcells` draws a diagram's:
    the host's plan (`planned`), at the block's `subcell_depth`, which
    writes each subcell's part at its level, as Stick's front end writes a
    diagram's; then each level, the deepest first, each of its subcells run
    by the host given its part and its callees', a `--callee` each, their
    parts and the cells that their drawings drew, the level below, and drawn
    by the drawing step's script mode on a `Layout` of the block's whole
    circuit masked by its part (`Layout.part`), whose cells' Library is all
    that its placer reads of it; then the block's own layout, run given the
    plan's directory and level 1's cells (`--subcells`, `--subcell-cells`)
    and drawn on a `Layout` given level 1's subcells, their parts and
    cells, the plan's `--parts`, as the build's actions draw it
    (ledare/layout/layout.bzl, `_script_actions`). A script without
    subcells plans none, and its own layout alone is run and drawn."""
    plan = work / "subcells"
    parts_of_level_one = work / "parts"
    planned(host, script, variant, work, plan, subcell_depth, parts_of_level_one)
    depth = f"--subcell-depth={subcell_depth}"
    written = diagram.levels(plan, subcell_depth)
    # Each level's subcells, the deepest first, each given its callees'
    # cells from the level below.
    for level in range(len(written), 0, -1):
        cells = work / f"level_{level}_cells"
        below = work / f"level_{level + 1}_cells"
        for at in written[level - 1]:
            parts = [
                plan / f"level_{level + 1}" / name / "part.binpb"
                for name in diagram.callees_of(at)
            ]
            called = [
                placement_pb2.Subcell(
                    part=part_pb2.Part.FromString(path.read_bytes()),
                    cells=cell_pb2.Library.FromString(
                        (below / path.parent.name / "cells.binpb").read_bytes()
                    ),
                )
                for path in parts
            ]
            part = part_pb2.Part.FromString((at / "part.binpb").read_bytes())
            out = work / f"subcell_{part.name}"
            out.mkdir()
            outputs = evaluated(
                host,
                script,
                variant,
                out,
                children,
                [
                    f"--part={at / 'part.binpb'}",
                    *(
                        f"--callee={path}|{below / path.parent.name / 'cells.binpb'}"
                        for path in parts
                    ),
                    depth,
                ],
            )
            layout = Layout(block, pdk, children, called, part=part)
            drawn_on(layout, parameters, script, outputs, part.name)
            drawn_cells = cells / part.name / "cells.binpb"
            drawn_cells.parent.mkdir(parents=True)
            drawn_cells.write_bytes(
                layout.cell.library(pdk.name).SerializeToString(deterministic=True)
            )
    level_one = work / "level_1_cells"
    layout = Layout(
        block, pdk, children, diagram.subcells(parts_of_level_one, level_one)
    )
    outputs = evaluated(
        host,
        script,
        variant,
        work,
        children,
        [
            f"--subcells={parts_of_level_one}",
            f"--subcell-cells={level_one}",
            depth,
        ],
    )
    return drawn_on(layout, parameters, script, outputs)


def drawn_by_program(
    host: Path,
    program: Path,
    script: diagram.Diagram,
    variant: diagram.Variant,
    block: Block,
    pdk: Pdk,
    children: ChildCells | None,
    parameters: Message,
    work: Path,
    subcell_depth: int = 1,
) -> diagram.DrawnLayout:
    """The cells' Library of the variant drawn from `script` in `variant`,
    given `children`, in `work`, by the build's steps: as
    `drawn_with_subcells` draws it, the host's plan, each subcell's run and
    drawing level by level and then the block's own, but each drawing the
    drawing program's, `program` (diagram.py, `run_drawing`), on the command
    line that the build's action gives it (ledare/layout/layout.bzl,
    `_script_subcell` and `_script_actions`), read back from what it wrote
    (`diagram.read_drawn`), with the rows that the host placed placed again
    in the process (`placed`), as the program places them."""
    plan = work / "subcells"
    parts_of_level_one = work / "parts"
    planned(host, script, variant, work, plan, subcell_depth, parts_of_level_one)
    depth = f"--subcell-depth={subcell_depth}"
    written = diagram.levels(plan, subcell_depth)
    variant_words = diagram.drawing_variant(
        script,
        variant,
        diagram.parameters_text(variant, parameters, work / "drawing_parameters.txtpb"),
    )
    child_words = diagram.children_given(children, work)
    for level in range(len(written), 0, -1):
        cells = work / f"level_{level}_cells"
        below = work / f"level_{level + 1}_cells"
        for at in written[level - 1]:
            parts = [
                plan / f"level_{level + 1}" / name / "part.binpb"
                for name in diagram.callees_of(at)
            ]
            callees = [
                f"--callee={path}|{below / path.parent.name / 'cells.binpb'}"
                for path in parts
            ]
            part = part_pb2.Part.FromString((at / "part.binpb").read_bytes())
            out = work / f"subcell_{part.name}"
            out.mkdir()
            outputs = evaluated(
                host,
                script,
                variant,
                out,
                children,
                [f"--part={at / 'part.binpb'}", *callees, depth],
            )
            drawn_cells = cells / part.name / "cells.binpb"
            drawn_cells.parent.mkdir(parents=True)
            diagram.run_drawing(
                program,
                [
                    "draw",
                    *variant_words,
                    *child_words,
                    f"--part={at / 'part.binpb'}",
                    f"--declarations={outputs.declarations}",
                    f"--statements={outputs.statements}",
                    f"--rows={outputs.rows}",
                    f"--expanded={outputs.expanded}",
                    f"--cells={drawn_cells}",
                    f"--drawing={out / 'drawing.binpb'}",
                    *callees,
                ],
            )
    level_one = work / "level_1_cells"
    level_one.mkdir(exist_ok=True)
    outputs = evaluated(
        host,
        script,
        variant,
        work,
        children,
        [
            f"--subcells={parts_of_level_one}",
            f"--subcell-cells={level_one}",
            depth,
        ],
    )
    drawn = work / "drawn"
    drawn.mkdir()
    diagram.run_drawing(
        program,
        [
            "draw",
            *variant_words,
            f"--subcells={parts_of_level_one}",
            f"--subcell-cells={level_one}",
            f"--declarations={outputs.declarations}",
            f"--statements={outputs.statements}",
            f"--rows={outputs.rows}",
            f"--expanded={outputs.expanded}",
            *diagram.block_outputs(drawn, choices=False),
            *child_words,
        ],
    )
    layout = Layout(
        block, pdk, children, diagram.subcells(parts_of_level_one, level_one)
    )
    native = placed(
        layout,
        parameters,
        Declarations.FromString(outputs.declarations.read_bytes()),
        Statements.FromString(outputs.statements.read_bytes()),
        script.block,
    )
    return diagram.read_drawn(
        drawn, block, layout, native, outputs.expanded, choices=None
    )


# The reference's prefix, by which ledare/layout/references.py tells a
# procedural layout's reference from a diagram's.
PREFIX = "script:"

# The reference's fields, in its order.
_FIELDS = (
    "generator",
    "block",
    "script",
    "descriptors",
    "pdks",
    "host",
    "draw",
    "subcell_depth",
)


@dataclass
class ScriptLayout:
    """A block's procedural layout drawn in a tool's or a test's process
    (`child_cells.Drawer`):
    `schematic`, the block's schematic generator, `script`, the script and
    its schema, `host`, the host's program, and `draw_program`, the drawing
    program. It writes the variant's files from the schematic and the
    parameters and runs the build's two steps on them, its drawings the
    drawing program's, as the build's actions draw it (`drawn_by_program`):
    its cell (`__call__`) and its drawing read back from what the program
    wrote (`draw`, `drawn`, a `diagram.DrawnLayout`); and its `Layout` by the
    Python's step for the tests that read the Python drawing's own state
    (`drawn_by_python`). A script that places blocks, in its rows of cells, is given
    their cells, as a diagram's `DiagramLayout` is (`child_cells.drawn`,
    which draws them first in the process). Cells are cached by the
    parameters, the Pdk's identity and the children's cells, as a
    diagram's are."""

    schematic: Generator[Any]
    script: diagram.Diagram
    host: Path
    # The block's `subcell_depth`, the levels of its script's subcells,
    # which the host's plan holds them to (`ledare_block`).
    subcell_depth: int = 1
    # The drawing program, `draw` (ledare/layout/draw), which `__call__`
    # runs as the build's drawing actions do; None where only `draw`,
    # `drawn` and `written` are called.
    draw_program: Path | None = None
    _cache: dict[tuple[bytes, int, bytes], tuple[Pdk, Cell]] = field(
        default_factory=dict, repr=False, compare=False
    )

    @property
    def name(self) -> str:
        """The script's name, which errors name."""
        return f"{self.script.block}'s {self.script.name}"

    @staticmethod
    def of(reference: str, locate: Callable[[str], Path] = Path) -> ScriptLayout:
        """The layout that `reference` names, as the build writes it
        (ledare/ledare.bzl, `_drawer_reference`): `script:` and then
        `field=value` pairs joined by `;`, the block's schematic generator,
        "module:function", its label, its script's and its descriptor
        set's paths, its PDKs, joined by commas, the host's path and the
        drawing program's, each path found by `locate`, as a test's
        runfiles find their rlocation paths, and the block's
        `subcell_depth`, the levels of its script's subcells, which it
        draws as the build does. A ValueError where it isn't one."""
        if not reference.startswith(PREFIX):
            raise ValueError(f"{reference} is no procedural layout's")
        given: dict[str, str] = {}
        for pair in reference.removeprefix(PREFIX).split(";"):
            key, equals, value = pair.partition("=")
            if not equals or key not in _FIELDS or key in given:
                raise ValueError(f"{reference}: {pair!r} is no field of it")
            given[key] = value
        if set(given) != set(_FIELDS):
            missing = ", ".join(f for f in _FIELDS if f not in given)
            raise ValueError(f"{reference} lacks {missing}")
        depth = given["subcell_depth"]
        if not depth.isdigit():
            raise ValueError(
                f"{reference}: subcell_depth={depth} is no number of levels"
            )
        return ScriptLayout(
            diagram.schematic_generator(given["generator"]),
            diagram.Diagram(
                locate(given["script"]),
                locate(given["descriptors"]),
                tuple(given["pdks"].split(",")),
                given["block"],
                script=True,
            ),
            locate(given["host"]),
            int(depth),
            locate(given["draw"]),
        )

    def __call__(
        self, parameters: Message, pdk: Pdk, children: ChildCells | None = None
    ) -> Cell:
        """The cell drawn from `parameters` on `pdk`, given `children`, by
        the drawing program, as the build's actions draw it (`library`),
        once for each set of children's cells: every call is checked as
        `draw` checks it, a drawn cell or not."""
        self._check(self.schematic(parameters, pdk), children)
        key = (
            parameters.SerializeToString(deterministic=True),
            id(pdk),
            diagram.children_digest(children),
        )
        entry = self._cache.get(key)
        if entry is None:
            entry = (pdk, from_library(self.library(parameters, pdk, children)))
            self._cache[key] = entry
        return entry[1]

    def library(
        self, parameters: Message, pdk: Pdk, children: ChildCells | None = None
    ) -> cell_pb2.Library:
        """The cells' Library drawn afresh from the script at `parameters`
        on `pdk`, given `children`, as `drawn` draws it."""
        return self.drawn(parameters, pdk, children).library

    def draw(
        self, parameters: Message, pdk: Pdk, children: ChildCells | None = None
    ) -> diagram.DrawnLayout:
        """The layout drawn afresh from the script at `parameters` on
        `pdk`, and finished, given `children`, the cells of the blocks that
        its schematic places, as `drawn` draws it: a LayoutError, naming
        what to pass, for a schematic that places blocks without the cells
        of each of their modules."""
        return self.drawn(parameters, pdk, children)

    def written(
        self, parameters: Message, pdk: Pdk, children: ChildCells | None = None
    ) -> Written:
        """What the host writes of the script at `parameters` on `pdk`,
        given `children`, read, the build's first step alone, without the
        drawing: for a tool or a test that reads the script's rows,
        statements or graph, as the double tail's parity test reads them, or
        draws them itself. A ScriptError where the host refuses the
        variant, as it refuses a script with subcells, whose block's run
        places the cells that their drawings draw (`drawn`)."""
        block = self.schematic(parameters, pdk)
        self._check(block, children)
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            variant = diagram.variant_files(
                block, pdk, parameters, work, self.schematic.name
            )
            return evaluated(self.host, self.script, variant, work, children).read()

    def drawn(
        self, parameters: Message, pdk: Pdk, children: ChildCells | None = None
    ) -> diagram.DrawnLayout:
        """The layout drawn afresh by the build's two steps, the drawing
        program's drawings among them, and read back from what it wrote
        (`drawn_by_program`): its subcells first, level by level, then the
        block, as the build's actions draw them, at the block's
        `subcell_depth`, with the host's `Expanded` and what the lowering
        drew of the block's own layout, for a tool or a test that reads the
        routing or inspects the routes. A LayoutError where it has no
        drawing program."""
        if self.draw_program is None:
            raise LayoutError(
                f"{self.script.block}: a procedural layout is drawn in a tool's "
                "process by the drawing program, which it lacks: give "
                "`draw_program`, //ledare/layout/draw:draw, as the block's "
                "reference does"
            )
        block = self.schematic(parameters, pdk)
        self._check(block, children)
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            variant = diagram.variant_files(
                block, pdk, parameters, work, self.schematic.name
            )
            return drawn_by_program(
                self.host,
                self.draw_program,
                self.script,
                variant,
                block,
                pdk,
                children,
                parameters,
                work,
                self.subcell_depth,
            )

    def drawn_by_python(
        self, parameters: Message, pdk: Pdk, children: ChildCells | None = None
    ) -> Drawn:
        """The layout drawn afresh by the Python's drawing step, as the
        drawers drew before the drawing program drew for them, its subcells
        first (`drawn_with_subcells`): the `Layout` itself, finished, the
        host's `Expanded` and what its lowering drew, for the tests that read
        the Python drawing's own state, until they move
        (proposals/layout_in_rust.md, 7c-2a)."""
        block = self.schematic(parameters, pdk)
        self._check(block, children)
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            variant = diagram.variant_files(
                block, pdk, parameters, work, self.schematic.name
            )
            return drawn_with_subcells(
                self.host,
                self.script,
                variant,
                block,
                pdk,
                children,
                parameters,
                work,
                self.subcell_depth,
            )

    def _check(self, block: Block, children: ChildCells | None) -> None:
        """A LayoutError, naming what to pass, where `children` lack the
        cells of a module that `block` places (`diagram.missing_children`)."""
        missing = diagram.missing_children(block, children)
        if missing:
            raise LayoutError(
                f"{self.script.block}: {block.name} places {', '.join(missing)}, "
                "whose cells a procedural layout drawn in a tool's process is "
                "given, as the build gives its actions the cells that the "
                "children's layout actions drew: pass `children`, the children's "
                "cells drawn first (ledare.layout.child_cells.drawn, by the layouts "
                "of the children that the block's target declares)"
            )
