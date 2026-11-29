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
`ScriptLayout` (ledare/layout/drawers/script_drawer.py), which the build
names to it by a reference, `script:` (`ScriptLayout.of`,
ledare/layout/references.py), given the children's cells drawn first, as a
diagram's `DiagramLayout` is; the host's steps that it runs are here
(`evaluated`, `planned`).

A script with subcells (procedural_layouts.md, "Subcells") is drawn so too
(drawers/script_drawer.py, `drawn_by_program`): the host's plan first, which
writes each subcell's part at its level; then each level, the deepest first,
each subcell's host run and drawing; then the block's own layout, given
level 1's parts and cells; as the build draws them, the plan an action, each level a
`map_directory` template of the diagram's, which runs each subcell's host
run and drawing, and the block's two actions given level 1's parts and
cells (ledare/layout/layout.bzl, `_script_actions`, `_subcells_level`).
draw/draw_reference.py's script mode draws each by the Python's drawing
step (`drawn_from`), given a subcell's part or the block's subcells, which
draw_test holds the drawing program to.
"""

from __future__ import annotations

import subprocess
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.message import Message

from ledare.circuit import circuit_pb2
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
from ledare.schematic.schematic import Block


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
