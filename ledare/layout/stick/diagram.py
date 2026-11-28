"""A block's layout drawn from its stick diagram, by the framework's chain
of build actions (proposals/done/stick_blocks.md, step 3;
decisions/routing.md, "A block's stick diagram is drawn by a chain
of build actions, ...").

A block's BUILD names its diagram (`ledare_block(layout =
"<block>.stk")`), and no Python of the block's draws it: the build draws
each declared variant on each of its PDKs in four actions, each a step
here, whose outputs are build outputs that a target shows
(`<name>_<pdk>_stick`), a parent's rows' step and drawing given the cells
that its children's own layout actions drew, which its rows of cells
place:

1. `declarations`: Stick's front end, `stick_declarations`, which reads
   the diagram, evaluates it in the variant and writes the rows'
   declarations and the statements that the rows draw by;
2. `rows`: the rows placed from those declarations by a program of
   Rust's, `place_rows` (ledare/layout/rows/place_rows.rs), which runs no
   Python: through the rows' crate, with the inputs that the rows' inputs'
   crate derives from the schematic's intents and the statements, as
   `place` places them here (`Layout.place_declarations`), and writes the
   placed rows (rows/placed.proto's `Rows`);
3. `expand`: Stick's expansion, `stick_expand`, on those rows: the graph,
   its statements, the cell's abutting edges, its pins' places, the layers
   that it leaves open and each name's provenance;
4. `draw`: the rows placed again in a `Layout` of the variant's circuit,
   which must place them as step 2 did, a row of cells' cells as
   instances of the layout's cell (ledare/layout/draw/draw_reference.py),
   the expansion's statements, edges
   and pins stated, the graph lowered once, through routing/lowered.py,
   which runs the lowering's program, and the layout finished; the action
   then writes what every layout action writes (ledare/layout/generate.py,
   `write`).

A diagram's subcells (stick_format.md, "Subcells") are drawn by chains of
their own: the front end, given `Subcells`, writes each one's files, at its
level, and the block's own declarations of its derived source, and the
build chains each subcell's rows, expansion (`expand` given its `part`)
and drawing, a `Layout` of the block's whole circuit masked by its part,
from those files alone and the parts and cells of the subcells that it
calls, the level below its own (`callees`), deepest level first; the
block's steps then read its derived source, level 1's parts
(`called_parts`) and their cells (`subcells`), which its rows of cells
place (decisions/routing.md, "A diagram's subcells are drawn by chains of
their own, ...").

A step fails at the diagram's places: the front end's diagnostics and the
expansion's refusals as those programs render them, the rows' errors,
which name the diagram's line, and each failure of the lowering's whose
records name the graph's things, a conflict, an unproven separation,
unanchored coordinates, values that the box decides and a work limit's
open choices, with each thing of the diagram's in it named by its place,
through the expansion's provenance and its index (`located`). No block
code runs in any of them: the
parameters are decoded by the descriptors of the block's protos, which
the build gives, and the schematic is the circuit that the block's
`name_<pdk>_schematic_circuit` wrote.

A tool or a test that draws the block at parameters that no target
declares, as a sweep does, or a child of a parent there, runs the same
steps in its process, Stick's programs as processes of their own, through
`DiagramLayout`, which the build names to it by a reference
(`DiagramLayout.of`, ledare/layout/references.py); a parent's diagram
given its children's cells, which the tool draws first, as the build's
draw step is given those that its children's layout actions drew; and a
diagram's subcells drawn first, level by level, then the block, at the
depth that the reference gives (`drawn_with_subcells`).
"""

from __future__ import annotations

import ast
import builtins
import hashlib
import importlib
import os
import signal
import subprocess
import sys
import tempfile
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, field
from functools import partial
from pathlib import Path
from typing import Any

from google.protobuf import descriptor_pb2, message_factory, text_format
from google.protobuf.message import DecodeError, Message

from ledare import units
from ledare.circuit.net_images import images
from ledare.layout import abutment, cell_pb2, golden_pb2
from ledare.layout.cell import Cell, Edge, from_library
from ledare.layout.child_cells import ChildCells
from ledare.layout.draw_failure_pb2 import DrawFailure
from ledare.layout.errors import LayoutError, ProgramError
from ledare.layout.geometry import Rect
from ledare.layout.layout import (
    Layout,
    NativeRows,
    parameters_no_matched_enclosures,
    parameters_pins_field,
    parameters_single_cuts,
)
from ledare.layout.model import part_pb2
from ledare.layout.routing.graph_messages import graph_of_message
from ledare.layout.routing.lowered import (
    DrawnGraph,
    apply_lowering,
    objects_of,
)
from ledare.layout.routing.lowering import lowering_pb2
from ledare.layout.routing.lowering.failures import OpenChoices, OpenPair
from ledare.layout.routing.lowering.messages import (
    choices_message,
    drawn_of_message,
    error_of_message,
    limits_of_message,
    room_of_message,
)
from ledare.layout.routing.lowering.metric import (
    CENTRE,
    FRAME,
    ROW,
    BoxDependent,
    ConstraintError,
    Room,
    Unanchored,
    WorkLimit,
    point_of,
)
from ledare.layout.routing.lowering.results import Drawn as LoweringDrawn
from ledare.layout.routing.lowering.results import Limits, Unproven
from ledare.layout.routing.lowering.rows import Rows as LoweredRows
from ledare.layout.routing.lowering.rows_messages import rows_of_message
from ledare.layout.rows import inputs as rows_inputs
from ledare.layout.rows import placement_pb2
from ledare.layout.rows.declarations_pb2 import Declarations, DeclaredRow, StatedGap
from ledare.layout.rows.placed_pb2 import Rows
from ledare.layout.statements_messages import statement_of_message
from ledare.layout.statements_pb2 import Statements
from ledare.layout.stick import choices_pb2, diagram_choices
from ledare.layout.stick.expansion import expansion_pb2
from ledare.layout.tech import Tech, TechError
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block, Generator

# The stages at which a diagram fails with a DiagramError, in order: the
# lowering after them fails with its own errors, each that names the
# graph's things located at the diagram's places (`located`).
STAGES = ("declarations", "placement", "expansion")

# The lowering's failures whose records name the graph's things, which
# `located` places: a conflict, an unproven separation, unanchored
# coordinates, values that the box decides, and a work limit or a budget
# met, with what its pass left open.
LOCATED = (ConstraintError, Unproven, Unanchored, BoxDependent, WorkLimit)


class DiagramError(LayoutError):
    """A layout that its stick diagram can't draw: at `stage`, one of
    `STAGES`, with what fails there at the diagram's places, as the front
    end and the expansion render their diagnostics (`diagnostics`), or the
    rows' error, which names the diagram's line (placement); of its
    subcell `subcell`, by its def's name, where a subcell's own steps
    fail, as the build's steps name it (stick/stick_failures.rs, `banner`)."""

    def __init__(
        self, stage: str, block: str, diagnostics: str, subcell: str = ""
    ) -> None:
        self.stage = stage
        self.diagnostics = diagnostics
        self.subcell = subcell
        of = f"'s subcell {subcell}" if subcell else ""
        said = {
            "declarations": f"its stick diagram{of} fails in the variant",
            "placement": f"the rows that its stick diagram{of} declares can't be placed",
            "expansion": f"Stick's expansion refuses its diagram{of} on the rows placed",
        }[stage]
        super().__init__(f"{block}: {said}:\n{diagnostics.rstrip()}")


@dataclass(frozen=True)
class Programs:
    """Stick's programs and what they read beside a diagram, by their
    paths, as the build gives them: the front end's `stick_declarations`,
    the expansion's `stick_expand`, and pdk.proto's descriptor set, by
    which the front end reads a PDK's layers; and the drawing program,
    `draw` (ledare/layout/draw), which the build's drawing actions run, and
    a drawer in a tool's process too (`DiagramLayout.__call__`), None where
    only the front end and the expansion run."""

    declarations: Path
    expand: Path
    pdk_descriptors: Path
    draw: Path | None = None


@dataclass(frozen=True)
class Diagram:
    """A block's stick diagram and its schema, as its BUILD states them:
    the file, the descriptor set of the protos of the block's code, which
    holds its parameters message, the block's PDKs, which type the
    diagram's formulas (stick_format.md, "Typing from the parameters'
    descriptor"), and the block's label, which errors name."""

    path: Path
    descriptors: Path
    pdks: tuple[str, ...]
    block: str
    # A procedural layout's script in place of the diagram, which the
    # drawing step draws by its script mode, a function of its own
    # (ledare/layout/procedural/script_layout.py, `drawn_on`).
    script: bool = False
    # The subcell whose derived source `path` is, by its def's name, if it
    # is one (stick_format.md, "Subcells"), which its diagnostics name, as
    # the front end and the expansion name it.
    subcell: str = ""

    @property
    def name(self) -> str:
        """What its diagnostics name: its file's name, or a subcell's derived
        source's subcell, "compensation", as the front end and the
        expansion name it ("compensation:4")."""
        return self.subcell or self.path.name

    @property
    def kind(self) -> str:
        """What it is, in an error's words."""
        return "procedural layout" if self.script else "stick diagram"

    @property
    def writer(self) -> str:
        """What writes the layout's things, in an error's words."""
        return "script" if self.script else "diagram"


@dataclass(frozen=True)
class Variant:
    """A variant's files, as `stick_check`, `stick_declarations` and
    `stick_expand` read them, by their paths: its parameters in binary, of
    the message `message`, by its full name, its schematic's circuit, its
    nets' images and its PDK's descriptor; and its name and PDK, which its
    diagnostics name."""

    name: str
    pdk: str
    message: str
    parameters: Path
    circuit: Path
    images: Path
    descriptor: Path

    @property
    def flag(self) -> str:
        """Its `--variant`."""
        files = (self.parameters, self.circuit, self.images, self.descriptor)
        return "--variant=" + ":".join([self.name, self.pdk, *map(str, files)])


def message_of(text: str, source: str) -> str:
    """The full name of the message of a block's built parameters, `text`,
    the file `source`, from its header's `# proto-message:` line, which
    the build writes at the head of every block's parameters
    (ledare/merged_parameters.py, `write`): a ValueError where it has
    none."""
    for line in text.splitlines():
        if not line.startswith("#"):
            break
        _, colon, name = line.partition("# proto-message:")
        if colon:
            return name.strip()
    raise ValueError(f"{source} has no `# proto-message:` header")


# A descriptor set, a protoc's FileDescriptorSet. (descriptor_pb2 has no
# stubs, so the class comes from its descriptor, and what it holds is Any.)
_FILE_SET: Any = message_factory.GetMessageClass(
    descriptor_pb2.DESCRIPTOR.message_types_by_name["FileDescriptorSet"]
)


def parameters_of(descriptors: Path, message: str, data: bytes) -> Message:
    """The parameters in binary, `data`, decoded as `message` by the
    descriptor set `descriptors`, the protos of the block's code as the
    build compiled them, so that no block code is imported: a message of
    its own pool, whose fields the framework finds by their types' full
    names (`parameters_single_cuts`)."""
    files = _FILE_SET.FromString(descriptors.read_bytes())
    # Each file once, in a pool of their own.
    unique = {file.name: file for file in files.file}
    classes = message_factory.GetMessages(list(unique.values()))
    if message not in classes:
        raise ValueError(f"{descriptors} has no message {message}")
    found = classes[message]()
    found.ParseFromString(data)
    return found


def _run(
    program: Path, diagram: Diagram, programs: Programs, variant: Variant, *flags: str
) -> subprocess.CompletedProcess[str]:
    """`program`, one of Stick's, on `diagram` in `variant`, with `flags`
    after its own; a RuntimeError where its inputs don't read (exit 2)."""
    ran = subprocess.run(
        [
            str(program),
            f"--diagram={diagram.path}",
            f"--descriptors={diagram.descriptors}",
            f"--message={variant.message}",
            f"--pdks={','.join(diagram.pdks)}",
            f"--pdk-descriptors={programs.pdk_descriptors}",
            variant.flag,
            *flags,
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if ran.returncode not in (0, 1):
        raise RuntimeError(f"{program.name} on {diagram.path}: {ran.stderr}")
    return ran


# The name of the block's own layout's derived source where it isn't the
# diagram itself, byte for byte, as in a diagram with subcells, which its
# sources and diagnostics name, "layout:17", as a subcell's derived source
# is named by its def, "compensation:4": a format's word, which no subcell
# may take as its name, and no file of the block's; the front end's
# `ROOT` (expansion/stick_declarations.rs), which names it so.
ROOT = "layout"


@dataclass(frozen=True)
class Subcells:
    """Where the front end writes what each subcell's chain and the block's
    own read, as the build gives them (stick_format.md, "Subcells"):
    `directory`, of each subcell's files, `level_<k>/<def>/` at its level
    k; `parts`, of level 1's parts alone, at the same paths, which the
    block's own steps read,
    so that an edit of a subcell that changes neither its part nor its
    cells reruns none of them; and `source`, the directory of the block's
    own layout's derived source, which its later steps read in the
    diagram's place (`derived_source`)."""

    directory: Path
    parts: Path
    source: Path


def declarations(
    programs: Programs,
    diagram: Diagram,
    variant: Variant,
    output: Path,
    statements: Path,
    subcell_depth: int = 1,
    subcells: Subcells | None = None,
) -> None:
    """Step 1: the rows' declarations of `diagram` in `variant`, a binary
    `ledare.rows.Declarations`, written to `output`, and the statements
    that the rows draw by, a binary `ledare.Statements`, to `statements`,
    as `stick_declarations` writes them: a DiagramError at the stage
    `declarations` with the front end's diagnostics, each at its place,
    where the diagram fails in the variant. `subcell_depth` is the block's
    (`ledare_block`'s `subcell_depth`), the levels of subcells that its
    diagram may nest, 1 where a subcell calls none (stick_format.md,
    "Subcells"). Without `subcells`, a diagram with a subcell fails, as one
    that nothing draws subcells of.

    Given `subcells`, as the build gives them, the front end writes each
    subcell's files there, and the block's own declarations and statements
    of its derived source, which it writes into `Subcells.source`; then
    each part that the block's own layout calls is copied apart
    (`Subcells.parts`). The front end names the derived source in its
    declarations' sources and in what it refuses of it, decided before it
    declares it, and writes it under that name into `Subcells.source`: as
    the diagram where it is the diagram itself, byte for byte, as a diagram
    without subcells or a note is, so that the steps after read the same
    bytes and name the diagram's own lines; else, as a diagram with
    subcells or a note, `ROOT`, its lines being no lines of the file's, so
    that no step names the file at a line that holds another statement.
    The steps after read it by its file (`derived_source`), and name it
    so."""
    flags = [
        f"--output={output}",
        f"--statements={statements}",
        f"--subcell-depth={subcell_depth}",
    ]
    if subcells is not None:
        flags += [f"--subcells={subcells.directory}", f"--source={subcells.source}"]
    ran = _run(programs.declarations, diagram, programs, variant, *flags)
    if ran.returncode:
        raise DiagramError("declarations", diagram.block, ran.stdout)
    if subcells is not None:
        called_parts(subcells.directory, subcells.parts)


def derived_source(directory: Path) -> Path:
    """The block's own layout's derived source in `directory`, as
    `declarations` writes it (`Subcells.source`): its one file, named as
    the diagram or `ROOT`. A ValueError for a directory of more or none."""
    found = sorted(directory.iterdir())
    if len(found) != 1:
        raise ValueError(
            f"{directory}: the block's own layout's derived source is its one file, "
            f"not {len(found)}"
        )
    return found[0]


def called_parts(directory: Path, parts: Path) -> None:
    """Copies the part of each subcell that the front end wrote in
    `directory`, `level_1/<def>/part.binpb`, to the same path in `parts`,
    which it makes: what the block's own steps read of its subcells beside
    their cells (`subcells`), as `place_rows`, `stick_expand` and `draw`
    read the parts of `level_1` of the directory that they are given. A
    directory without `level_1` gives an empty `parts`."""
    parts.mkdir(parents=True, exist_ok=True)
    level = directory / "level_1"
    if not level.is_dir():
        return
    for at in sorted(level.iterdir()):
        copy = parts / "level_1" / at.name
        copy.mkdir(parents=True)
        (copy / "part.binpb").write_bytes((at / "part.binpb").read_bytes())


def callees(arguments: Sequence[str]) -> list[placement_pb2.Subcell]:
    """The subcells that a subcell calls, as `--callee` arguments give them
    to its drawing, each "<part.binpb>|<cells.binpb>", its part, as the front
    end wrote it at the level below the caller's (`level_<k>/<def>/`), and the
    cells that its own drawing drew, sorted by name, as `place_rows` reads
    them and the rows' placement's request carries them
    (`PlaceRequest.subcells`). A ValueError for an argument of no part or no
    cells."""
    found: list[placement_pb2.Subcell] = []
    for argument in arguments:
        part, bar, cells = argument.partition("|")
        if not bar or not part or not cells:
            raise ValueError(
                f"--callee={argument}: give a callee's part and its cells, "
                "<part>|<cells>"
            )
        found.append(
            placement_pb2.Subcell(
                part=part_pb2.Part.FromString(Path(part).read_bytes()),
                cells=cell_pb2.Library.FromString(Path(cells).read_bytes()),
            )
        )
    return sorted(found, key=lambda s: s.part.name)


def subcells(directory: Path, cells: Path) -> list[placement_pb2.Subcell]:
    """The subcells that `stick_declarations` wrote in `directory`
    (`--subcells`), each of `level_1/<def>/`, its part (`part.binpb`), with
    the cells that its own drawing drew, `cells`' `<def>/cells.binpb`,
    sorted by name, as `place_rows` reads them (`--subcells`,
    `--subcell-cells`) and the rows' placement's request carries them
    (`PlaceRequest.subcells`): none where `level_1` isn't there, as the
    build gives no directory for a level that no subcell reaches. A
    ValueError for a part not named after its directory."""
    level = directory / "level_1"
    if not level.is_dir():
        return []
    found: list[placement_pb2.Subcell] = []
    for at in level.iterdir():
        part = part_pb2.Part.FromString((at / "part.binpb").read_bytes())
        if part.name != at.name:
            raise ValueError(
                f"{at}: the part of {part.name!r}, in {at.name}'s directory"
            )
        library = cell_pb2.Library.FromString(
            (cells / at.name / "cells.binpb").read_bytes()
        )
        found.append(placement_pb2.Subcell(part=part, cells=library))
    return sorted(found, key=lambda s: s.part.name)


def place(
    layout: Layout,
    parameters: Message,
    declared: Declarations,
    statements: Statements,
    block: str,
    subcell: str = "",
) -> NativeRows:
    """Step 4, and step 2 where a tool runs the steps in its process
    (`drawn`): the rows that `declared` declares placed on `layout`,
    as `Layout.place_declarations` places them, after the statements that
    the rows draw by, `statements`, and the parameters' matched devices
    that keep their layers' least enclosures are stated. A block on a
    diagram states its single cuts there, and its exceptions file gives their
    reasons (decisions/routing.md, "A stick diagram states cuts in the
    forms of today's statements, ..."), so parameters that state any
    (`single_cuts`) are a LayoutError, as are parameters that state their
    pins' places in two fields (`stated_pins`), before anything is placed.
    The rows' errors are a DiagramError at the stage `placement`, each
    naming the diagram's line that declares the row
    (`Declaration.source`), of the block's subcell `subcell`, where they
    are its rows, whose lines are its derived source's. The build's step
    2, `place_rows`, places them and refuses the parameters alike, in
    these words. A subcell's own drawing (`Layout.part`) reads none of the
    block's pins' places, as its pins stand at no edge of the block's."""
    if layout.part is None:
        stated_pins(parameters, block)
    if parameters_single_cuts(parameters):
        raise LayoutError(
            f"{block}: its parameters state single cuts (`single_cuts`), but it "
            "draws from its stick diagram, which states them itself, their "
            "reasons given in its exceptions file (`guideline_decline` for "
            "`redundant_cuts`): remove them from its parameters"
        )
    layout.state(*parameters_no_matched_enclosures(parameters))
    try:
        layout.state(*(statement_of_message(m) for m in statements.statements))
        return layout.place_declarations(declared)
    except ValueError as error:
        raise DiagramError("placement", block, str(error), subcell) from error


def placed_rows(
    diagram: Diagram,
    variant: Variant,
    declarations: Path,
    statements: Path,
    output: Path,
    children: ChildCells | None,
    part: Path | None = None,
    subcells: Sequence[placement_pb2.Subcell] = (),
) -> placement_pb2.Placed:
    """Step 2 where a drawer runs the steps in a tool's or a test's process
    (`drawn_by_program`): the rows that the declarations at `declarations`
    declare placed after the statements at `statements` by the build's
    rows step itself, the crate that place_rows runs (`rows_step`), of the
    same inputs, in this process (rows/inputs.py, `placed_rows`), written
    to `output`, the `ledare.rows.Rows` that the
    expansion and the drawing program read (`--rows`), empty where none are
    placed, and the placement's whole result returned, what only a caller
    reads of the rows as placed: of `diagram`'s block in `variant`, given
    the children's cells,
    `children`, the part of the subcell whose rows these are, `part`, and
    the subcells that its rows of cells place, `subcells`; of a script's
    declarations as a test edited them, placed again as the drawing program
    places a script's (procedural/edited_steps.py). Where they can't be
    placed, what the Python's `place`, or a script's `placed`, raised of
    it, from the parts of the refusal, never from its words
    (`rows_refused`)."""
    found = rows_inputs.placed_rows(
        script=diagram.script,
        block=diagram.block,
        message=variant.message,
        descriptors=diagram.descriptors.read_bytes(),
        parameters=variant.parameters.read_bytes(),
        circuit=variant.circuit.read_bytes(),
        pdk=variant.descriptor.read_bytes(),
        declarations=declarations.read_bytes(),
        statements=statements.read_bytes(),
        cells=[c.library.SerializeToString(deterministic=True) for c in children or ()],
        part=part.read_bytes() if part is not None else None,
        subcells=[
            (
                s.part.SerializeToString(deterministic=True),
                s.cells.SerializeToString(deterministic=True),
            )
            for s in subcells
        ],
    )
    if isinstance(found, rows_inputs.RowsRefusal):
        raise rows_refused(found, diagram)
    output.write_bytes(found.rows)
    return found.placed


def rows_refused(refusal: rows_inputs.RowsRefusal, diagram: Diagram) -> Exception:
    """What the Python's `place` raised of the rows of `diagram`'s block
    that its drawer couldn't place, of the parts of the refusal, each of its
    kind: the rows themselves, a DiagramError at the stage "placement", of
    their subcell, or of a script's rows, as its `placed` raised them, a
    LayoutError of their words after the opening that names its procedural
    layout; any other refusal, raised before the rows were placed, of its
    class, a LayoutError (the PDK's rules that make no `Tech` among them, in
    the words of the TechError that the Python's `Layout` raised so), a bare
    ValueError (a pin's place of no whole nm) or the rules' TechError; an
    error of another class, as the drawing
    program's record raises one (`_raised`); and an input that doesn't read,
    a RuntimeError, a fault of Ledare's."""
    block = diagram.block
    if refusal.kind == "unplaced" and diagram.script:
        of = f"'s subcell {refusal.subcell}" if refusal.subcell else ""
        return LayoutError(
            f"{block}: the rows that its procedural layout{of} declares can't be "
            f"placed:\n{refusal.words.rstrip()}"
        )
    if refusal.kind == "unplaced":
        return DiagramError("placement", block, refusal.words, refusal.subcell)
    if refusal.kind == "refused":
        refusals: dict[str, type[ValueError]] = {
            "LayoutError": LayoutError,
            "ValueError": ValueError,
            "TechError": TechError,
        }
        return refusals[refusal.error_class](refusal.words)
    if refusal.kind == "raised":
        return _raised(
            DrawFailure(
                kind=DrawFailure.RAISED,
                error_class=refusal.error_class,
                words=refusal.words,
            )
        )
    return RuntimeError(f"{block}: the rows' placement: {refusal.words}")


def rows_of(native: NativeRows) -> bytes:
    """The placed rows that `stick_expand` reads (`--rows`), in binary."""
    assert native.placed is not None
    return native.placed.rows.SerializeToString(deterministic=True)


def expand(
    programs: Programs,
    diagram: Diagram,
    variant: Variant,
    rows: Path,
    output: Path,
    text: Path | None = None,
    part: Path | None = None,
    subcells: Path | None = None,
    callees: Sequence[Path] = (),
) -> None:
    """Step 3: `stick_expand` on `diagram` in `variant`, on the rows placed,
    `rows`: its `Expanded`, in binary, written to `output`, and as text to
    `text`, where given. A DiagramError at the stage `expansion` with the
    diagnostics, each at its place, where it refuses the diagram on the
    rows. Where it expands, what it prints is printed, the cells' pins that
    no symmetry statement gives an image as placed, at their places
    (`Expanded.unpaired`), which Bazel shows as the action's output: listed,
    never failing. A derived source (stick_format.md, "Subcells") is
    expanded given a subcell's part, `part`, with the parts of the subcells
    that it calls, `callees`, or the directory of the parts of the subcells
    that the block's own layout calls, `subcells`, as `stick_expand` takes
    them (`--part`, `--callee`, `--subcells`)."""
    ran = _run(
        programs.expand,
        diagram,
        programs,
        variant,
        f"--rows={rows}",
        f"--output={output}",
        *([f"--text={text}"] if text is not None else []),
        *([f"--part={part}"] if part is not None else []),
        *([f"--subcells={subcells}"] if subcells is not None else []),
        *(f"--callee={callee}" for callee in callees),
    )
    if ran.returncode:
        raise DiagramError("expansion", diagram.block, ran.stdout, diagram.subcell)
    if ran.stdout:
        sys.stdout.write(ran.stdout)


def _edges(words: Sequence[str]) -> tuple[Edge, ...]:
    """The edges that `words` name, as `Layout.abut` takes them."""
    found: list[Edge] = []
    for word in words:
        edge = next((e for e in abutment.SIDES if e == word), None)
        if edge is None:
            raise LayoutError(f"{word!r} is no edge of a cell")
        found.append(edge)
    return tuple(found)


# A pin's place as `stated_pins` gives it: its port and where it stands
# along its edge, in nm, None where it states no place.
type _Pin = tuple[str, int | None]


def _pin(pin: Any) -> _Pin:
    """`pin`, a `ledare.EdgePin` of any pool, as `stated_pins` gives it."""
    return pin.port, units.length_nm(pin.at) if pin.HasField("at") else None


def stated_pins(parameters: Message, block: str) -> list[_Pin]:
    """The pins' places that `parameters`, a message of the parameters'
    own pool, state, in their one top-level repeated `ledare.EdgePin`
    field, found by its type (`parameters_pins_field`):
    a LayoutError naming `block` for a message with two such fields, rather
    than one read and the other ignored. Each is its port and its place in nm,
    as the expansion writes the diagram's `pins_at`, so that `at { um: 1 }`
    and `at { nm: 1000 }` are one place."""
    name = parameters_pins_field(parameters, block)
    return [_pin(pin) for pin in getattr(parameters, name)] if name else []


def draw(
    layout: Layout,
    parameters: Message,
    native: NativeRows,
    expanded: expansion_pb2.Expanded,
    diagram: Diagram,
    declared: Declarations | None = None,
) -> DrawnGraph:
    """Step 4: `expanded`'s graph lowered once on `layout`, whose rows
    `native` it was expanded on, and the layout finished: the cell's
    abutting edges and its pins' places stated as `Layout.abut` and
    `Layout.pins_at`, which must be those that the parameters state, if
    they state any: the same ports in the same order, at the same places in
    nm (`stated_pins`);
    its statements stated; the graph lowered; and, once it is lowered,
    what the expansion says of the drawn cell (`mark`) and of its rows of
    cells' statements (`cells`).

    All of it is one transaction (`Layout.transaction`): drawn on a copy
    of `layout`, which `layout` takes in one commit once everything has
    succeeded, `finish` included. So a failure anywhere, a statement
    refused, a lowering's conflict, a `meet` that the drawn cell refuses
    (`met`), a problem that `finish` finds, leaves `layout` exactly as it
    was given, every field of it, whatever a later change of this step
    writes. A failure of the lowering's whose records name the graph's things (`LOCATED`) is raised
    with each thing of the diagram's in it named by its place, and each
    place's line shown after it, and the room that a conflict needs said
    by the diagram's gap statements, which `declared`, the rows'
    declarations, place (`located`). Gives what
    the lowering drew, with the rows that it drew on, which a tool that
    inspects the routes reads (ledare/layout/routing/inspection.py). A
    subcell's own drawing (`Layout.part`) reads none of the block's pins'
    places."""
    stated = stated_pins(parameters, diagram.block) if layout.part is None else []
    if stated and [_pin(p) for p in expanded.pins_at] != stated:
        raise LayoutError(
            f"{diagram.block}: the parameters state where its pins stand, but its "
            f"{diagram.kind}, {diagram.name}, doesn't place them there "
            f"(`pins_at`): give the parameters' pins to the {diagram.writer}'s "
            "`pins_at`"
        )
    graph = graph_of_message(expanded.graph)
    with layout.transaction() as drawing:
        if expanded.abut:
            drawing.abut(*_edges(expanded.abut))
        if expanded.pins_at:
            drawing.pins_at(expanded.pins_at)
        drawing.state(*(statement_of_message(m) for m in expanded.statements))
        try:
            lowered = apply_lowering(drawing, graph, native.pins, objects_of(native))
        except LOCATED as error:
            raise located(error, diagram, expanded, declared) from None
        mark(drawing, expanded)
        cells(drawing, expanded, diagram)
        drawing.finish()
    return lowered


def chosen(
    layout: Layout, expanded: expansion_pb2.Expanded, diagram: Diagram
) -> choices_pb2.DiagramChoices:
    """What the lowering of `expanded` on `layout` chose, once `draw` has
    drawn it from `diagram`, in the diagram's names
    (`diagram_choices.reported`): each record of its choices
    (`Layout.lowered_choices`, the last, as a diagram's drawing lowers
    once) with its names at their places in the file that the drawing
    read, its derived source, named as its diagnostics name it, a
    subcell's by its def's name, and with the statements that would state
    its rooms and its gaps (proposals/done/stick_blocks.md, 6e). The build's
    drawing writes it beside the cell, a subcell's in its level's
    directory (the drawing program's `--choices`)."""
    if not layout.lowered_choices:
        raise RuntimeError(
            f"{diagram.block}: its {diagram.kind}, {diagram.name}, was drawn "
            "with no lowering whose choices it reports, which `draw` lowers "
            "once: a fault of Ledare's"
        )
    return diagram_choices.reported(
        choices_message(layout.lowered_choices[-1]),
        expanded,
        diagram.name,
        diagram.path.read_bytes(),
        diagram.subcell,
    )


def cells(layout: Layout, expanded: expansion_pb2.Expanded, diagram: Diagram) -> None:
    """What `expanded` says of the diagram's rows of cells, done on
    `layout` once its graph is lowered, where the rows stand then
    (`Layout.native_rows`), before `finish` checks the cell: each pin that a
    `pass_through` passes (`Expanded.passed`) drawn as a copy of the cell's
    pin, its contact's metal, on the port's net, of the drawing that drew
    the pin, which the contact carries (`Layout.pass_pin`), and pinned as
    the port, as a Python parent pins a
    placed block's pin; but of a port that the
    schematic places at an edge (`Block.edges`), where a parent joins it,
    the pins that reach that edge of the cell drawn so far alone, where one
    does (`_at_edge`), of every pin that any statement passes of the port
    (`_by_port`), so that one statement for each row passes what one for
    both does: the DAC comparator's `topp` at its arrays' top plates'
    columns, which reach its bottom edge, and not at the comparator's input
    that each meets; each `meet` checked on the drawn
    cell (`met`); and each `exclude_fill` stated as `Layout.exclude_fill`,
    its rows' instances its members."""
    native = layout.native_rows
    edges = layout.schematic.edges
    box = layout.cell.bbox if expanded.passed else None
    for port, contacts in _by_port(expanded).items():
        assert native is not None, "a pin passed through is a row's"
        assert box is not None, "a cell with rows of cells drawn"
        pins = [
            (_placed(native, contact), native.contact(contact)) for contact in contacts
        ]
        edge = edges.get(port)
        if edge is not None:
            pins = [
                (i, c) for i, c in pins if _at_edge(c.shape.rect, box, edge)
            ] or pins
        for instance, contact in pins:
            layout.pass_pin(instance, contact, port)
    met(layout, expanded, diagram)
    for excluded in expanded.fill_exclusions:
        layout.exclude_fill(*excluded.members, why=excluded.why)


def _placed(native: NativeRows, contact: str) -> str:
    """The instance that places the cell whose pin is the rows' `contact`,
    by the name that its row gives its cells' pins
    (`<row>.<instance>.<port>`, rows/native.rs)."""
    return next(
        placement.name
        for row in native.rows
        for placement in row.placements
        if contact.startswith(f"{row.name}.{placement.name}.")
    )


def _by_port(expanded: expansion_pb2.Expanded) -> dict[str, list[str]]:
    """The contacts that `expanded`'s `pass_through` statements pass
    (`Expanded.passed`), by the port that they pass, in their order, each
    once: a port's pins are passed together, whichever statements pass them
    (`pass_through(x1, x2)` or `pass_through(x1)` and `pass_through(x2)`)."""
    found: dict[str, list[str]] = {}
    for passed in expanded.passed:
        contacts = found.setdefault(passed.port, [])
        for contact in passed.contacts:
            if contact not in contacts:
                contacts.append(contact)
    return found


def _at_edge(rect: Rect, box: Rect, edge: Edge) -> bool:
    """Whether `rect` reaches `edge` of `box`, as `pinning.unreached` takes
    a pin to reach it."""
    if edge == "top":
        return rect.y1 >= box.y1
    if edge == "bottom":
        return rect.y0 <= box.y0
    if edge == "right":
        return rect.x1 >= box.x1
    return rect.x0 <= box.x0


def met(layout: Layout, expanded: expansion_pb2.Expanded, diagram: Diagram) -> None:
    """Each `meet` of `expanded` (`Expanded.meets`) on the cell drawn on
    `layout`, where its rows stand (`Layout.native_rows`): its two sets'
    pins on the meet's net, each pin of one touching a pin of the other on
    its layer, as the rows' placement placed them to, and the drawn metal
    of the meet's net on that layer, merged, every shape of it, those that
    cross the seam among them, crossing the seam at each two that touch
    over stretches each at least the layer's least width (`necks`), as the
    rows' placement holds it (rows/instances.rs's `seam`). A LayoutError at
    the meet's place
    where they don't, as a lowering that placed the rows again could leave
    them, naming the pins that touch none, or the neck."""
    native = layout.native_rows
    if not expanded.meets:
        return
    assert native is not None, "a meet's pins are its rows'"
    text = diagram.path.read_bytes()
    flat = layout.flat_shapes()
    for meet in expanded.meets:
        a = [(name, native.pins[name]) for name in meet.a]
        b = [(name, native.pins[name]) for name in meet.b]
        wrong = [
            f"{name} is on {pin.net!r}" for name, pin in (*a, *b) if pin.net != meet.net
        ]
        for these, those in ((a, b), (b, a)):
            for name, pin in these:
                if not any(
                    p.layer == pin.layer and p.rect.touches(pin.rect) for _, p in those
                ):
                    wrong.append(f"{name} touches no pin of the other set")
        if wrong:
            place = _at(diagram.name, text, Place(meet.start, meet.end, ""))
            raise LayoutError(
                f"{diagram.block}: {place}: {meet.name}: its pins don't meet on "
                f"{meet.net!r} in the drawn cell: {'; '.join(wrong)}"
            )
        narrow: list[str] = []
        for name, pin in a:
            for other, there in b:
                if there.layer != pin.layer or not pin.rect.touches(there.rect):
                    continue
                if pin.rect.y0 == there.rect.y1:
                    seam = pin.rect.y0
                elif pin.rect.y1 == there.rect.y0:
                    seam = pin.rect.y1
                else:
                    continue
                on = [
                    s.rect for s in flat if s.layer == pin.layer and s.net == meet.net
                ]
                width = layout.tech.layer(pin.layer).min_width_nm
                reach = (
                    min(pin.rect.x0, there.rect.x0),
                    max(pin.rect.x1, there.rect.x1),
                )
                narrow += [
                    f"{name} and {other} meet on {pin.layer} only from x = {x0} to "
                    f"{x1} nm at y = {seam} nm, {x1 - x0} nm, under its least width "
                    f"of {width} nm"
                    for x0, x1 in necks(on, seam, width)
                    if x0 < reach[1] and reach[0] < x1
                ]
        if narrow:
            place = _at(diagram.name, text, Place(meet.start, meet.end, ""))
            raise LayoutError(
                f"{diagram.block}: {place}: {meet.name}: its pins' metal joins in a "
                f"neck in the drawn cell: {'; '.join(sorted(set(narrow)))}"
            )


def necks(rects: Sequence[Rect], seam: int, width: int) -> list[tuple[int, int]]:
    """Where the merged metal of `rects`, one net's on one layer, crosses
    the line y = `seam` over a stretch shorter than `width`, the layer's
    least, each stretch from x to x: of the rectangles that hold the line
    from just below it, those that end at it and those that cross it, and
    of those that hold it from just above, those that start at it and those
    that cross it, each side's stretches along it merged, and each stretch
    of both, which the merged metal crosses the line by, a neck between two
    inner corners where it is shorter than the width (an m3 bar below from
    0 to 1000 nm and one above from 900 to 1900, which share 100, under
    gf180mcuD's M3.1 of 280). A pad that ends at the line within a wider
    rectangle that crosses it adds no stretch of its own."""

    def merged(spans: list[tuple[int, int]]) -> list[tuple[int, int]]:
        found: list[tuple[int, int]] = []
        for x0, x1 in sorted(spans):
            if found and x0 <= found[-1][1]:
                found[-1] = (found[-1][0], max(found[-1][1], x1))
            else:
                found.append((x0, x1))
        return found

    below = merged([(r.x0, r.x1) for r in rects if r.y0 < seam <= r.y1])
    above = merged([(r.x0, r.x1) for r in rects if r.y0 <= seam < r.y1])
    shared = [
        (max(a0, b0), min(a1, b1))
        for a0, a1 in below
        for b0, b1 in above
        if max(a0, b0) < min(a1, b1)
    ]
    return [(x0, x1) for x0, x1 in merged(shared) if x1 - x0 < width]


def mark(layout: Layout, expanded: expansion_pb2.Expanded) -> None:
    """What `expanded` says of the drawn cell beside its graph, its
    statements, its edges and its pins, set on `layout` once its graph is
    lowered: a drawing
    that is its own image top to bottom as a whole
    (`Expanded.top_to_bottom`, a `mirror_y` of the layout's one frame
    without `within`) marks the cell so (`Cell.top_to_bottom`), so that its
    fill is mirrored across its middle row too (ledare/layout/fill/fill.py;
    decisions/layout_library.md, "A block carries its own fill, ..."). The
    harness of framework_tests marks what it draws by it too, so that the
    two draw alike. And the layers that the diagram leaves open
    (`Expanded.open_layers`, its `leave_open` statements) are stated as
    `Layout.leave_open`, one call each, with its reason, so that the fill
    leaves them to a parent (decisions/layout_library.md, "A block carries
    its own fill, ...")."""
    if expanded.top_to_bottom:
        layout.cell.top_to_bottom = True
    for opened in expanded.open_layers:
        layout.leave_open(*opened.layers, why=opened.why)


@dataclass(frozen=True)
class Place:
    """Where a name of the expansion's graph comes from in the diagram: its
    entry's text range, in bytes of the file, and what it is in the
    diagram's words (expansion.proto's `Origin`); of a script's, also its
    callers' ranges, the innermost first, which a diagram's leave empty."""

    start: int
    end: int
    what: str
    callers: tuple[tuple[int, int], ...] = ()


def places(expanded: expansion_pb2.Expanded) -> dict[str, Place]:
    """Each name of `expanded`'s graph, and each object of the placed rows
    that its provenance traces, by its place in the diagram."""
    return {
        o.name: Place(
            o.start, o.end, o.what, tuple((c.start, c.end) for c in o.callers)
        )
        for o in expanded.provenance
    }


def variables(expanded: expansion_pb2.Expanded) -> dict[str, Place]:
    """Each of the lowering's own variables that `expanded` places, by its
    name as the lowering spells it (metric.py's `ROW`, `FRAME`, `CENTRE`),
    built of the names that the expansion records, never read apart: a
    row's offset (`$row.<row>`) at its band's definition, of each row that
    the provenance's objects name (`Origin.row`); a frame's
    (`$frame.<name>`) at its definition, of each frame of the index that
    the declarations name (`FrameIndex.name`); and a correspondence's free
    centre (`$centre.<name>`) at its statement."""
    found: dict[str, Place] = {}
    for o in expanded.provenance:
        if o.row and ROW + o.row not in found:
            found[ROW + o.row] = Place(
                o.start, o.end, f"the offset of the row `{o.row}`, as the rows place it"
            )
    for frame in expanded.frames:
        if frame.name:
            label = (
                f"`{frame.label}`"
                if frame.label
                else f"named by its top labelled band's label, `{frame.name}`"
            )
            found[FRAME + frame.name] = Place(
                frame.start,
                frame.end,
                f"the offset of the frame {label}, as the rows place it",
            )
    traced = places(expanded)
    for correspondence in expanded.graph.correspondences:
        at = traced.get(correspondence.name)
        if at is not None:
            found[CENTRE + correspondence.name] = Place(
                at.start, at.end, f"the free centre of {at.what}", at.callers
            )
    return found


def _position(text: bytes, offset: int) -> tuple[int, int, int, int]:
    """Of the byte `offset` in `text`: its line and column, from 1, the
    column in characters, and its line's start and end, in bytes."""
    start = text.rfind(b"\n", 0, offset) + 1
    end = text.find(b"\n", offset)
    if end < 0:
        end = len(text)
    line = text[:offset].count(b"\n") + 1
    return line, len(text[start:offset].decode()) + 1, start, end


def render(path: str, text: bytes, place: Place, message: str) -> str:
    """`message` at `place` in `text`, the file `path`, as the front end
    renders a diagnostic (stick_frontend's `Diagnostic::render`):
    `path:line:column: message`, the line, and carets under the place's
    part of it."""
    start = min(place.start, len(text))
    end = max(start, min(place.end, len(text)))
    line, column, line_start, line_end = _position(text, start)
    width = max(len(text[start : min(end, line_end)].decode()), 1)
    return (
        f"{path}:{line}:{column}: {message}\n"
        f"{text[line_start:line_end].decode()}\n"
        f"{' ' * (column - 1)}{'^' * width}\n"
    )


def shown(path: str, text: bytes, place: Place, message: str) -> str:
    """`message` at `place` in `text`, as `render` renders it, then each of
    the place's callers, `called here`, as the procedural layouts' host
    renders its own errors (procedural_host's `Diagnostic::render`); a
    diagram's place, without callers, as `render` renders it."""
    return render(path, text, place, message) + "".join(
        render(path, text, Place(start, end, ""), "called here")
        for start, end in place.callers
    )


def _at(path: str, text: bytes, place: Place) -> str:
    """`path:line:column` of `place` in `text`."""
    line, column, _, _ = _position(text, min(place.start, len(text)))
    return f"{path}:{line}:{column}"


@dataclass(frozen=True)
class Placed:
    """A name of a lowering's failure's at its place in the diagram, as a
    report holds it (the draw report's `Outcome.places`): the name, its
    place, and where its range starts, its line and its column, from 1, the
    column in characters, as `render` gives them."""

    name: str
    place: Place
    line: int
    column: int


def _named(
    error: ValueError, expanded: expansion_pb2.Expanded, found: Mapping[str, Place]
) -> list[str]:
    """The names of `error`'s records that `found` places, each once, in
    the order first named: of a conflict, its rows' routing objects and
    sources, but an order that its client labels, which its rows' reasons
    name by that label already, as a diagram labels each by its text; of an
    unproven separation, its first pair's owners, its ruled-out pair's
    relations' items and their rows' names, then each lack's two owners and
    the fills' owners among them; of unanchored coordinates and of values
    that the box decides, their points (`Unanchored.points`, `point_of`);
    and of a work limit, the items of each pair whose order its pass left
    open, by the tracks and columns that hold them (`_pairs`), then the
    first via of each group of vias that choose their cuts together, which
    is all that its record holds of the group (`OpenChoices.rooms`)."""
    labelled = {o.name for o in expanded.graph.orders if o.label}
    names: list[str] = []
    if isinstance(error, ConstraintError):
        rows = error.conflict.rows if error.conflict is not None else ()
        names = [n for row in rows for n in (*row.names, row.source)]
    elif isinstance(error, Unproven):
        names = [error.lacking.first, error.lacking.second]
        for ruled in error.ruled_out.relations if error.ruled_out else ():
            names += ruled.order.items
            names += [
                n for row in ruled.conflict.rows for n in (*row.names, row.source)
            ]
        for lack in error.lacks:
            names += [lack.first, lack.first_fill, lack.second, lack.second_fill]
    elif isinstance(error, Unanchored):
        names = [point for point, _ in error.points]
    elif isinstance(error, BoxDependent):
        names = [point_of(name)[0] for name in error.names]
    elif isinstance(error, WorkLimit) and error.open_ is not None:
        for _, pairs in _pairs(error.open_, expanded):
            names += [item for pair in pairs for item in pair.items]
        names += error.open_.rooms
    found_names: list[str] = []
    for name in names:
        if name in found and name not in labelled and name not in found_names:
            found_names.append(name)
    return found_names


def _holders(expanded: expansion_pb2.Expanded) -> tuple[dict[str, str], list[str]]:
    """What holds each node and segment of `expanded`'s graph in the
    diagram, as the expansion's index gives it (`Expanded.frames`), in the
    diagram's words, "the track `t_tail`" or "the column `tail_col`", and
    those words in the index's order, frames left to right, each frame's
    tracks top to bottom and then its columns left to right. A node is held
    by the first track whose wire's run stops at it, else the first column
    that it joins, as a via where a column joins a track is the track's; a
    segment by what holds both of its ends, else either, first in that
    order, as a column's piece is its column's and a wire's escape its
    track's. What no track or column holds, a rows' object, a strap's or a
    rail's piece, isn't among them."""
    by_node: dict[str, list[str]] = {}
    order: list[str] = []
    for frame in expanded.frames:
        held: list[tuple[str, list[str]]] = [
            (
                f"the track `{track.label}`",
                [stop for wire in track.wires for stop in wire.stops],
            )
            for track in frame.tracks
        ] + [
            (f"the column `{column.label}`", list(column.nodes))
            for column in frame.columns
        ]
        for words, nodes in held:
            order.append(words)
            for node in nodes:
                by_node.setdefault(node, []).append(words)
    holder = {node: words[0] for node, words in by_node.items()}
    for segment in expanded.graph.segments:
        start = by_node.get(segment.start, [])
        end = by_node.get(segment.end, [])
        either = [w for w in start if w in end] or start or end
        if either:
            holder[segment.name] = either[0]
    return holder, order


# What a work limit's listing calls what no track or column of the
# diagram's holds.
_UNHELD = "what no track or column holds"


def _pairs(
    open_: OpenChoices, expanded: expansion_pb2.Expanded
) -> list[tuple[str, list[OpenPair]]]:
    """The pairs whose order a pass left open (`OpenChoices.pairs`), grouped
    by the diagram's tracks and columns that hold their two items
    (`_holders`), each group in the diagram's words, "between the track
    `i3` and the column `inp`", "within the track `t_tail`" or "between
    things that no track or column holds", the most
    pairs first, a stable sort, so that groups of as many keep the order
    in which the record first names them, and each group's pairs in the
    record's order, the graph's."""
    holder, order = _holders(expanded)
    rank = {words: k for k, words in enumerate(order)}
    groups: dict[tuple[str, str], list[OpenPair]] = {}
    for pair in open_.pairs:
        held = sorted(
            (holder.get(item, _UNHELD) for item in pair.items[:2]),
            key=lambda words: rank.get(words, len(rank)),
        )
        key = (held[0], held[-1])
        groups.setdefault(key, []).append(pair)
    found: list[tuple[str, list[OpenPair]]] = []
    for (first, second), pairs in sorted(groups.items(), key=lambda g: -len(g[1])):
        if first != second:
            words = f"between {first} and {second}"
        elif first == _UNHELD:
            words = "between things that no track or column holds"
        else:
            words = f"within {first}"
        found.append((words, pairs))
    return found


def _counted(n: int, one: str, more: str) -> str:
    """`n` of what `one` calls one, and `more` more or none."""
    return f"{n} {one if n == 1 else more}"


def _left_open(
    open_: OpenChoices, expanded: expansion_pb2.Expanded, locate: Callable[[str], str]
) -> list[str]:
    """What a work limit's pass left open, in the diagram's names, each
    named by `locate`, as a note after its words, which count them: each
    pair whose order it left open, grouped by the diagram's tracks and
    columns that hold its items (`_pairs`), the most pairs first; and each
    choice of vias' cuts by its group's first via, which is all that the
    record holds of it (`OpenChoices.rooms`), said to stand for the vias
    that choose their cuts with it."""
    notes: list[str] = []
    grouped = _pairs(open_, expanded)
    if grouped:
        lines = [
            "The pairs whose order it left open, by the tracks and the columns of "
            "the diagram that hold their items, the most pairs first:"
        ]
        for words, pairs in grouped:
            lines.append(f"  {words}, {_counted(len(pairs), 'pair', 'pairs')}:")
            lines += [
                "    " + " and ".join(locate(item) for item in pair.items)
                for pair in pairs
            ]
        notes.append("\n".join(lines))
    if open_.rooms:
        rooms = [locate(room) for room in open_.rooms]
        listed = ", ".join(rooms[:-1]) + (" and " if len(rooms) > 1 else "") + rooms[-1]
        notes.append(
            "The choices of vias' cuts that it left open, each named by the first "
            "via of its group, which stands for the vias that choose their cuts "
            f"with it: {listed}."
        )
    return notes


def _lacks(error: Unproven, locate: Callable[[str], str]) -> list[str]:
    """Of an unproven separation of more than one pair, each pair that the
    proof lacks a separation between, in the graph's order, each owner
    named by `locate` with its layer, and a fill's by the object whose
    shapes it joins and the fill's owner (`Lack`); none for one pair, which
    its words say."""
    if len(error.lacks) < 2:
        return []
    lines = ["The pairs of shapes that the proof lacks a separation between:"]
    for lack in error.lacks:
        shapes = []
        for owner, layer, fill in (
            (lack.first, lack.first_layer, lack.first_fill),
            (lack.second, lack.second_layer, lack.second_fill),
        ):
            by = f", the fill {locate(fill)}" if fill else ""
            shapes.append(f"{locate(owner)} ({layer}{by})")
        lines.append("  " + " and ".join(shapes))
    return ["\n".join(lines)]


def located(
    error: ValueError,
    diagram: Diagram,
    expanded: expansion_pb2.Expanded,
    declared: Declarations | None = None,
) -> ValueError:
    """`error`, a failure of the lowering's on the graph of `expanded`, with
    each name of the diagram's in its records named by its place,
    `name (mirror_bank.stk:12:9)`, and after it each of those places, in the
    order first named (`_named`), with its line and what it is in the
    diagram's words, as the front end renders a diagnostic, after its
    notes; of the same class, with the same records and limits, so that
    what reads its records reads them alike. Of a conflict, its rows'
    routing objects; of an unproven separation, its pair's two owners, each
    lack's, listed after its words where it lacks more than one, and a
    ruled-out pair's rows; of unanchored coordinates and of values that the
    box decides, each variable by its point; and of a work limit or a
    budget met in a pass's solve or its proof, its words kept, which count
    what the pass left open, and after them each pair whose order it left
    open, grouped by the diagram's tracks and columns that hold its items,
    the most pairs first, and each choice of vias' cuts by its group's
    first via (`_left_open`). A name is looked up whole, never split by its
    spelling: a graph's name and a rows' object by the provenance
    (`places`), the lowering's own variables by what the expansion records
    of them (`variables`). A name in a statement that a reason quotes keeps
    its words, as does a name that nothing places, as of another failure,
    and a failure that names nothing placed is given as it is. The room
    that a conflict needs is said by the diagram's gap statements that
    `declared`, the rows' declarations, place, where given
    (`_room_words`); and where finding that room, as its message asks for
    it, meets a work limit, the message gives the limit's words located, as
    one met finding the room at once is raised to `draw` and located there.

    A subcell's own drawing names its derived source (`Diagram.name`), as
    its steps' errors do, and a script's places show their callers. The
    diagram's text is read here, once, on the failure's path, while the
    drawing still has its source, and that limit's locating reads those
    bytes when it comes, as the source may be gone by then: a sweep says
    the error after `DiagramLayout.drawn` has removed it."""
    if not isinstance(error, LOCATED):
        return error
    found = {**variables(expanded), **places(expanded)}
    if not _named(error, expanded, found) and not isinstance(error, ConstraintError):
        return error
    return _located(
        error, diagram, expanded, declared, diagram.path.read_bytes(), found
    )


def _located(
    error: ValueError,
    diagram: Diagram,
    expanded: expansion_pb2.Expanded,
    declared: Declarations | None,
    text: bytes,
    found: Mapping[str, Place],
) -> ValueError:
    """`located` of `error`, of the diagram's text `text` and the places of
    its names `found`, as read where the failure was located."""
    named = _named(error, expanded, found)
    # A work limit met finding a conflict's room when its message asks for
    # it, which the message says, located as one met finding it at once is,
    # of the same text, whether or not the conflict names anything placed.
    limit = partial(
        _located,
        diagram=diagram,
        expanded=expanded,
        declared=declared,
        text=text,
        found=found,
    )
    if not named:
        return error.limited(limit) if isinstance(error, ConstraintError) else error

    def locate(name: str) -> str:
        place = found.get(name)
        if place is None:
            return name
        return f"{name} ({_at(diagram.name, text, place)})"

    written = "".join(
        shown(diagram.name, text, found[name], f"{name}: {found[name].what}")
        for name in named
    )
    where = f"Where the {diagram.writer} writes them:\n{written.rstrip()}"
    if isinstance(error, ConstraintError):
        # Located, its notes, which `located` drops, kept before the places,
        # and its room said by the diagram's gap statements.
        said = error.located(
            locate,
            None
            if declared is None
            else partial(_room_words, declared=declared, diagram=diagram, text=text),
            limit,
        )
        for note in error.notes:
            said = said.noted(note)
        return said.noted(where)
    if isinstance(error, Unproven):
        return error.located(locate, (*error.notes, *_lacks(error, locate), where))
    if isinstance(error, (Unanchored, BoxDependent)):
        points = (
            dict(zip(error.names, (p for p, _ in error.points), strict=True))
            if isinstance(error, Unanchored)
            else {n: point_of(n)[0] for n in error.names}
        )

        def variable(name: str) -> str:
            place = found.get(points[name])
            if place is None:
                return name
            return f"{name} ({_at(diagram.name, text, place)})"

        return error.located(variable, (*error.notes, where))
    assert isinstance(error, WorkLimit) and error.open_ is not None
    said = error
    for note in (*_left_open(error.open_, expanded, locate), where):
        said = said.noted(note)
    return said


def _row_name(row: DeclaredRow) -> str:
    """The name of the declared row `row`, "" for an item that is no row
    or names none."""
    kind = row.WhichOneof("row")
    if kind == "transistors":
        return row.transistors.name
    if kind == "taps":
        return row.taps.name
    value = {
        "resistors": row.resistors.name,
        "capacitors": row.capacitors.name,
        "capacitor_units": row.capacitor_units.name,
        "instances": row.instances.name,
    }.get(kind or "")
    return value.str if value is not None and value.WhichOneof("value") == "str" else ""


def _stated_gaps(
    declared: Declarations,
) -> tuple[dict[tuple[str, str, str], StatedGap], dict[tuple[str, str], StatedGap]]:
    """The gaps of `declared` that a statement states (`StatedGap.source`):
    each frame's between its rows, by the frame's name and the names of the
    rows above and below it, as the room names them (`RowGap.frame`,
    `upper`, `lower`); and those between the frames, by the names of the
    frames left and right of it (`FrameGap.left`, `right`)."""
    rows: dict[tuple[str, str, str], StatedGap] = {}
    for frame in declared.frames:
        names = [_row_name(r) for r in frame.rows]
        for k, gap in enumerate(frame.gaps):
            if gap.source and k + 1 < len(names):
                rows[(frame.name, names[k], names[k + 1])] = gap
    frames = [f.name for f in declared.frames]
    between: dict[tuple[str, str], StatedGap] = {}
    for k, gap in enumerate(declared.gaps):
        if gap.source and k + 1 < len(frames):
            between[(frames[k], frames[k + 1])] = gap
    return rows, between


def _statement(source: str, diagram: Diagram, text: bytes) -> Place | None:
    """The place of the statement that starts on the line that `source`
    names, `file:line`, of `diagram`'s text `text`: from its first character
    to the parenthesis that closes its call, over as many lines as the
    formatter wraps it on, strings and their brackets skipped; to its line's
    end, a separating comma left out, where no call closes; None where
    `source` names another file or no line of it."""
    name, _, number = source.rpartition(":")
    if name != diagram.name or not number.isdigit():
        return None
    lines = text.split(b"\n")
    line = int(number)
    if not 1 <= line <= len(lines):
        return None
    start = sum(len(t) + 1 for t in lines[: line - 1])
    body = lines[line - 1].rstrip()
    first = start + len(body) - len(body.lstrip())
    closed = _call_end(text, first)
    if closed is not None:
        return Place(first, closed, "")
    end = len(body) - 1 if body.endswith(b",") else len(body)
    return Place(first, start + end, "")


def _call_end(text: bytes, start: int) -> int | None:
    """The offset just past the parenthesis that closes the call that
    starts at `start` in `text`, its first `(` and every bracket after it
    counted, strings skipped, a triple-quoted one whole; None where it
    opens none, or no bracket closes it."""
    opened = text.find(b"(", start)
    if opened < 0 or b"\n" in text[start:opened]:
        return None
    depth = 0
    at = opened
    while at < len(text):
        if text.startswith((b'"""', b"'''"), at):
            ends = _string_end(text, at + 3, text[at : at + 3])
            if ends is None:
                return None
            at = ends
            continue
        char = text[at : at + 1]
        if char in (b'"', b"'"):
            ends = _string_end(text, at + 1, char)
            if ends is None:
                return None
            at = ends
            continue
        if char in b"([{":
            depth += 1
        elif char in b")]}":
            depth -= 1
            if depth == 0:
                return at + 1
        at += 1
    return None


def _string_end(text: bytes, at: int, quote: bytes) -> int | None:
    """The offset just past the `quote` that closes the string whose text
    starts at `at` in `text`, each character after a backslash skipped, so
    that an escaped quote doesn't close it; None where nothing closes it."""
    while at < len(text):
        if text[at : at + 1] == b"\\":
            at += 2
            continue
        if text.startswith(quote, at):
            return at + len(quote)
        at += 1
    return None


def _room_words(
    room: Room, *, declared: Declarations, diagram: Diagram, text: bytes
) -> str | None:
    """The room between the rows or the frames that a conflict needs
    (`Room`) said by the diagram's gap statements, in place of
    `Layout.place_rows`' and `place_frames`' gaps: each gap that must widen
    that a statement pins, an `exact_gap`, at that statement's place, which
    the rows' declarations hold (`StatedGap.source`), quoted whole, with the
    least at which the conflict's rows hold and where it stands placed, to
    raise it or remove it, as only those keep the lowering from widening
    them; then, by their rows' or frames' names, those that the lowering
    widens itself, a `least_gap`'s at least, which binds nothing that the
    room asks, with its statement's place, and those that no statement
    states. None where the room gives no gaps, where it widens none, and
    where no statement pins one that it widens, which the room's own words
    say (`Room.describe`)."""
    if room.undetermined is not None or room.gaps is None:
        return None
    rows, between = _stated_gaps(declared)
    pinned: list[tuple[StatedGap, int, int]] = []
    others: list[str] = []

    def other(
        named: str, least: int, placed_at: int, free: bool, gap: StatedGap | None
    ) -> str:
        said = f"{named} {least} nm (placed {placed_at}{'' if free else ', pinned'})"
        return said if gap is None else f"{said}, stated at least at {gap.source}"

    wider_rows = [g for g in room.gaps if g.least > g.placed]
    wider_frames = [g for g in room.frames if g.least > g.placed]
    for row_gap in wider_rows:
        gap = rows.get((row_gap.frame, row_gap.upper, row_gap.lower))
        if gap is not None and not row_gap.free:
            pinned.append((gap, row_gap.least, row_gap.placed))
        else:
            others.append(
                other(
                    f"{row_gap.upper} to {row_gap.lower}",
                    row_gap.least,
                    row_gap.placed,
                    row_gap.free,
                    gap,
                )
            )
    for frame_gap in wider_frames:
        gap = between.get((frame_gap.left, frame_gap.right))
        if gap is not None and not frame_gap.free:
            pinned.append((gap, frame_gap.least, frame_gap.placed))
        else:
            others.append(
                other(
                    f"frames {frame_gap.left} to {frame_gap.right}",
                    frame_gap.least,
                    frame_gap.placed,
                    frame_gap.free,
                    gap,
                )
            )
    if not pinned:
        return None
    if room.framed:
        where = (
            "the rows and the frames"
            if wider_rows and wider_frames
            else ("the frames" if wider_frames else "the rows")
        )
    else:
        where = "the rows"
    head = room.of or f"More room between {where}"
    lines = [
        f"{head} would let them all hold, at the least these, which the "
        f"{diagram.writer} pins nearer: raise each, or remove it to let the "
        "lowering derive the gap:"
    ]
    for gap, least, placed_at in pinned:
        words = f"{least} nm at the least (placed {placed_at})"
        place = _statement(gap.source, diagram, text)
        if place is None:
            lines.append(f"{gap.source}: {words}")
            continue
        statement = diagram_choices.one_line(text[place.start : place.end].decode())
        lines.append(
            render(diagram.name, text, place, f"{statement}: {words}").rstrip("\n")
        )
    if others:
        listed = ", ".join(others[:-1]) + (" and " if len(others) > 1 else "")
        lines.append(
            "The lowering widens the others itself, at the least: "
            f"{listed}{others[-1]}."
        )
    return "\n".join(lines)


def placed(
    error: ValueError, diagram: Diagram, expanded: expansion_pb2.Expanded
) -> tuple[Placed, ...]:
    """The names of `error`'s records that `located` places, each with its
    place and its line and column, in the order first named, as a report
    holds them for a reader that points at the text (the draw report's
    `Outcome.places`): none of a failure that names nothing placed, or of
    another kind (`LOCATED`)."""
    if not isinstance(error, LOCATED):
        return ()
    found = {**variables(expanded), **places(expanded)}
    text = diagram.path.read_bytes()
    named: list[Placed] = []
    for name in _named(error, expanded, found):
        place = found[name]
        line, column, _, _ = _position(text, min(place.start, len(text)))
        named.append(Placed(name, place, line, column))
    return tuple(named)


def variant_files(
    schematic: Block,
    pdk: Pdk,
    parameters: Message,
    work: Path,
    name: str,
) -> Variant:
    """The files of the variant of `schematic` on `pdk` at `parameters`,
    written into `work`, as a block's targets write a variant's, for a tool
    that draws at parameters that no target declares: its parameters in
    binary, as `name_<pdk>_parameters_binary` writes them; its circuit and
    its nets' images under the schematic's pairs, as
    `name_<pdk>_schematic_circuit` writes them; and its PDK's descriptor.
    Named `name`, which its diagnostics name."""
    package = schematic.package
    written = {
        "parameters": parameters.SerializeToString(deterministic=True),
        "circuit": package.SerializeToString(deterministic=True),
        "images": images(package, schematic.module.name).SerializeToString(
            deterministic=True
        ),
        "descriptor": pdk.descriptor.SerializeToString(deterministic=True),
    }
    for kind, data in written.items():
        (work / f"{kind}.binpb").write_bytes(data)
    descriptor = parameters.DESCRIPTOR
    assert descriptor is not None
    return Variant(
        name=name,
        pdk=pdk.name,
        message=descriptor.full_name,
        parameters=work / "parameters.binpb",
        circuit=work / "circuit.binpb",
        images=work / "images.binpb",
        descriptor=work / "descriptor.binpb",
    )


@dataclass(frozen=True)
class Drawn:
    """A layout drawn from its diagram in a tool's or a test's process: the
    layout, finished, and what the lowering drew (`DrawnGraph`), each shape
    by its thing's name, with the rows that it drew on, which a tool that
    inspects the routes reads, as the double tail's inspection does, as a
    procedural layout's `Drawn` gives them (script_layout.py); and what
    each of its lowerings chose, in the diagram's names (`chosen`), as the
    build's drawings write them: each subcell's, level by level from the
    deepest, each level's by its defs' names, then the block's own, the
    last."""

    layout: Layout
    lowered: DrawnGraph
    choices: tuple[choices_pb2.DiagramChoices, ...] = ()


def drawn(
    programs: Programs,
    diagram: Diagram,
    variant: Variant,
    layout: Layout,
    parameters: Message,
    work: Path,
) -> Drawn:
    """`layout` drawn from `diagram` in `variant`, the four steps run one
    after another in `work`, as a tool draws at parameters that no target
    declares: the same steps as the build's actions, but the rows placed
    once, here, for the expansion and the lowering both, as `place_rows`
    places them through the same Rust; with what its lowering chose
    (`chosen`)."""
    declared, statements = work / "declarations.binpb", work / "statements.binpb"
    declarations(programs, diagram, variant, declared, statements)
    rows_declared = Declarations.FromString(declared.read_bytes())
    native = place(
        layout,
        parameters,
        rows_declared,
        Statements.FromString(statements.read_bytes()),
        diagram.block,
    )
    rows = work / "rows.binpb"
    rows.write_bytes(rows_of(native))
    output = work / "expanded.binpb"
    expand(programs, diagram, variant, rows, output)
    expanded = expansion_pb2.Expanded.FromString(output.read_bytes())
    lowered = draw(layout, parameters, native, expanded, diagram, rows_declared)
    return Drawn(layout, lowered, (chosen(layout, expanded, diagram),))


def drawn_with_subcells(
    programs: Programs,
    diagram: Diagram,
    variant: Variant,
    block: Block,
    pdk: Pdk,
    children: ChildCells | None,
    parameters: Message,
    work: Path,
    subcell_depth: int = 1,
) -> Drawn:
    """The layout of `block` on `pdk` drawn from `diagram` in `variant`,
    given `children`, in `work`, as the build's actions draw it, its
    subcells among it (stick_format.md, "Subcells"): the front end given
    the subcells' directories (`declarations`, `Subcells`), at the block's
    `subcell_depth`, which refuses a call deeper than that; then each level,
    the deepest first, each of its subcells drawn on its own files and the
    parts and cells of those that it calls, the level below, its rows
    placed of its part, its derived source expanded and drawn, a `Layout` of
    the block's whole circuit masked by its part (`Layout.part`), whose
    cells' Library is all that its placer reads of it, as the build's
    template of each level draws it (ledare/layout/layout.bzl,
    `_subcells_level`); then the block's own layout, its `Layout` given
    level 1's subcells, their parts and cells (`subcells`), drawn from its
    own layout's derived source. Each step places the rows once, here, for
    its expansion and its lowering both, as `drawn` does. A diagram without
    subcells draws as `drawn` draws it, its derived source being the diagram
    itself, byte for byte, where it has no note; the drawing is the same
    either way. What each lowering chose comes with the layout, each
    subcell's as its level's template writes it and then the block's own
    (`Drawn.choices`), for a tool's process that reads them."""
    given = Subcells(work / "subcells", work / "parts", work / "source")
    declared, statements = work / "declarations.binpb", work / "statements.binpb"
    declarations(programs, diagram, variant, declared, statements, subcell_depth, given)
    written = levels(given.directory, subcell_depth)
    choices: list[choices_pb2.DiagramChoices] = []
    # Each level's subcells, the deepest first, as each template's actions
    # draw them, each given its callees' cells from the level below.
    for level in range(len(written), 0, -1):
        cells = work / f"level_{level}_cells"
        below = work / f"level_{level + 1}_cells"
        for at in written[level - 1]:
            parts = [
                given.directory / f"level_{level + 1}" / name / "part.binpb"
                for name in callees_of(at)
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
            drawn_cells = cells / at.name / "cells.binpb"
            drawn_cells.parent.mkdir(parents=True)
            library, chose = _subcell_drawn(
                programs,
                diagram,
                variant,
                block,
                pdk,
                children,
                parameters,
                at,
                work,
                called,
                parts,
            )
            drawn_cells.write_bytes(library.SerializeToString(deterministic=True))
            choices.append(chose)
    layout = Layout(block, pdk, children, subcells(given.parts, work / "level_1_cells"))
    own = Diagram(
        derived_source(given.source), diagram.descriptors, diagram.pdks, diagram.block
    )
    rows_declared = Declarations.FromString(declared.read_bytes())
    native = place(
        layout,
        parameters,
        rows_declared,
        Statements.FromString(statements.read_bytes()),
        diagram.block,
    )
    rows = work / "rows.binpb"
    rows.write_bytes(rows_of(native))
    output = work / "expanded.binpb"
    expand(programs, own, variant, rows, output, subcells=given.parts)
    expanded = expansion_pb2.Expanded.FromString(output.read_bytes())
    lowered = draw(layout, parameters, native, expanded, own, rows_declared)
    return Drawn(layout, lowered, (*choices, chosen(layout, expanded, own)))


class DrawingRefused(LayoutError):
    """The drawing program's refusal of a layout drawn in a tool's process
    (`run_drawing`): its words, as the build's drawing action prints them
    after the banner that names the step, which the build's steps print in
    the same words (stick/stick_failures.rs, `banner`); the program's step
    that refused it (`stage`, draw_failure.proto's `DrawFailure.Stage`);
    and, of a refusal before the files that the Python's step raised as
    another class than LayoutError itself, that class's name
    (`refusal_class`, "" otherwise). Of a refusal that is the lowering's
    own, what its words were made from, each part apart, as its record
    holds them (draw_failure.proto): the lowering's failure, of plain
    values, as its result is raised again (`lowering`, messages.py's
    `error_of_message`), the limits that the request that failed was
    solved at (`limits`) and, of a conflict between native rows, the room
    that its words asked for, as its request found it (`room`), or that it
    found none (`no_room`), or why it couldn't be found (`room_unfound`),
    or the work limit that finding it met, which its words say in the
    conflict's place (`room_limit`, `lowering` the conflict); None, False
    and "" of another refusal."""

    def __init__(
        self,
        words: str,
        *,
        stage: DrawFailure.Stage = DrawFailure.STAGE_UNSPECIFIED,
        refusal_class: str = "",
        lowering: ValueError | None = None,
        limits: Limits | None = None,
        room: Room | None = None,
        no_room: bool = False,
        room_unfound: str = "",
        room_limit: ValueError | None = None,
    ) -> None:
        super().__init__(words)
        self.stage = stage
        self.refusal_class = refusal_class
        self.lowering = lowering
        self.limits = limits
        self.room = room
        self.no_room = no_room
        self.room_unfound = room_unfound
        self.room_limit = room_limit


class DrawingStopped(RuntimeError):
    """The drawing program stopped at the deadline that a tool gave it
    (`run_drawing`'s `deadline`, in seconds of wall-clock time), with every
    process that it started, as nothing else bounds a run outside Bazel:
    the deadline, in its words (`deadline`)."""

    def __init__(self, deadline: float) -> None:
        super().__init__(
            f"the drawing program was stopped at its deadline, {deadline:g} s "
            "of wall-clock time"
        )
        self.deadline = deadline


def limit_words(limits: Limits | None) -> list[str]:
    """The drawing program's own flags of the lowering's `limits`, a tool's
    or a test's, none where None, a build's: as the lowering's program takes
    them (lower.rs), each number as Python writes it, and the workers where
    not one (draw/draw_arguments.rs, `LIMITS`; decisions/
    routing.md, "Budget the metric solve's work in CP-SAT's deterministic
    time and its conflicts, ...")."""
    if limits is None:
        return []
    found = [
        f"--work-limit={limits.work!r}",
        f"--conflict-limit={limits.conflicts}",
        f"--budget={limits.budget!r}",
    ]
    if limits.workers != 1:
        found.append(f"--workers={limits.workers}")
    return found


def _refused(failure: DrawFailure) -> DrawingRefused:
    """The DrawingRefused of the program's record of a refusal, with what
    the words of the lowering's own were made from, each decoded as the
    lowering's caller decodes its result's (messages.py): a fault of
    Ledare's, a RuntimeError, where one doesn't decode."""
    try:
        lowering = (
            error_of_message(failure.lowering) if failure.HasField("lowering") else None
        )
        limits = (
            limits_of_message(failure.limits) if failure.HasField("limits") else None
        )
        found = failure.WhichOneof("room_found")
        room = room_of_message(failure.room) if found == "room" else None
        room_limit = (
            error_of_message(failure.room_limit) if found == "room_limit" else None
        )
    except (ValueError, KeyError) as error:
        raise RuntimeError(
            f"the drawing program's record of its refusal doesn't decode: {error!r}"
        ) from error
    return DrawingRefused(
        failure.words,
        stage=failure.stage,
        refusal_class=failure.refusal_class,
        lowering=lowering,
        limits=limits,
        room=room,
        no_room=found == "no_room",
        room_unfound=failure.room_unfound if found == "room_unfound" else "",
        room_limit=room_limit,
    )


def run_drawing(
    program: Path, line: Sequence[str], deadline: float | None = None
) -> None:
    """The drawing program, `program`, run on `line`, a `draw` step's
    command line from the step on, as the build's drawing actions run it
    (ledare/layout/layout.bzl): what it prints written to this process's
    output, as the Python's step printed it. Where a tool gives a
    `deadline`, in seconds of wall-clock time, as no Bazel timeout bounds a
    tool that a designer runs, the program stopped there, with the
    processes that it started, the lowering's among them, a DrawingStopped
    (`_ran`); a test gives none, which Bazel's timeouts bound
    (decisions/routing.md, "Budget the metric solve's work ..."). Where it
    fails, what the
    Python's drawing raised of the same failure, from the record that it
    writes of it, each part apart (`--failure`, draw_failure.proto; Sol's
    review of !1379), never from its words: its refusal, a DrawingRefused of
    its words, and of the lowering's own refusal what they were made from
    (`_refused`); an error that the step didn't catch, its class's
    (`_raised`);
    its SystemExit of a line that it refuses, a RuntimeError of its words;
    and a signal that stops it, or a failure of no record, of an empty one,
    of one that doesn't decode or of one of no kind, a RuntimeError of its
    status and its own words, unread, as a fault of Ledare's, a signal named
    as lowered.py names one that stops the lowering's program (Sol's second
    re-check of !1379)."""
    with tempfile.TemporaryDirectory() as directory:
        written = Path(directory) / "failure.binpb"
        ran = _ran([str(program), *line, f"--failure={written}"], deadline)
        if ran.stdout:
            sys.stdout.write(ran.stdout)
        if ran.returncode == 0:
            return
        said = ran.stderr.rstrip("\n")
        if ran.returncode < 0:
            raise RuntimeError(
                f"the drawing was stopped by {_signal_name(-ran.returncode)}: {said}"
            )
        failure = _record(written)
    if failure is None:
        raise RuntimeError(f"{program.name} exited {ran.returncode}: {said}")
    if failure.kind == DrawFailure.REFUSED:
        raise _refused(failure)
    if failure.kind == DrawFailure.RAISED:
        raise _raised(failure)
    raise RuntimeError(failure.words)


def _ran(argv: list[str], deadline: float | None) -> subprocess.CompletedProcess[str]:
    """`argv` run to its end, its output captured: as `subprocess.run` runs
    it where `deadline` is None; else in a session of its own, so that at
    the deadline, or where this process is interrupted, it is stopped with
    every process that it started (`_stop`), at the deadline a
    DrawingStopped."""
    if deadline is None:
        return subprocess.run(argv, capture_output=True, text=True, check=False)
    with subprocess.Popen(
        argv,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        start_new_session=True,
    ) as process:
        try:
            out, said = process.communicate(timeout=deadline)
        except subprocess.TimeoutExpired:
            _stop(process)
            raise DrawingStopped(deadline) from None
        except BaseException:
            _stop(process)
            raise
    return subprocess.CompletedProcess(argv, process.returncode, out, said)


def _stop(process: subprocess.Popen[str]) -> None:
    """`process`, which leads a session of its own, killed with every
    process of its group, and waited for."""
    try:
        os.killpg(process.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    process.communicate()


def drawn_before_refusal(
    work: Path,
) -> tuple[LoweringDrawn | None, choices_pb2.DiagramChoices | None]:
    """What the drawing program wrote into `work`, as `block_outputs` names
    its files, of a layout that it refused once its lowering drew, at
    `finish` or at its choices, where its caller asked for its record
    (`--failure`): what its lowering drew and, of `finish`'s refusal, what it
    chose, in the diagram's names, None of each that it didn't write."""
    drawn, chose = work / "drawn.binpb", work / "choices.txtpb"
    return (
        drawn_of_message(lowering_pb2.Drawn.FromString(drawn.read_bytes()))
        if drawn.exists()
        else None,
        _choices_of(chose.read_bytes()) if chose.exists() else None,
    )


def _record(written: Path) -> DrawFailure | None:
    """The drawing program's record of its failure at `written`, or None
    where it wrote none, an empty one, one that doesn't decode or one of no
    kind that a caller raises: a fault of Ledare's, never the decoding's
    error."""
    try:
        failure = DrawFailure.FromString(written.read_bytes())
    except (FileNotFoundError, DecodeError):
        return None
    if failure.kind not in (DrawFailure.REFUSED, DrawFailure.RAISED, DrawFailure.EXIT):
        return None
    return failure


def _raised(failure: DrawFailure) -> Exception:
    """The error that the Python's step didn't catch, of the program's
    record of it: an OSError's own class (FileNotFoundError, ...) of its
    errno, strerror and filename, as `open` raised it; a ProgramError
    (errors.py), of the lowering's program stopped or failing; a protobuf
    DecodeError; a KeyError of the key that its words give the repr of;
    another class of the builtins, of its words; and a RuntimeError naming
    the class, where it names one, and the words, of any other."""
    kind, words = failure.error_class, failure.words
    found = getattr(builtins, kind, None) if kind else None
    if isinstance(found, type) and issubclass(found, OSError):
        if failure.HasField("errno"):
            return found(failure.errno, failure.strerror, os.fsdecode(failure.filename))
        return found(words)
    if kind == "ProgramError":
        return ProgramError(words)
    if kind == "DecodeError":
        return DecodeError(words)
    if kind == "KeyError":
        try:
            return KeyError(ast.literal_eval(words))
        except (ValueError, SyntaxError):
            return KeyError(words)
    if isinstance(found, type) and issubclass(found, Exception):
        return found(words)
    return RuntimeError(f"{kind}: {words}" if kind else words)


def _signal_name(number: int) -> str:
    """The signal's name, or its number where it has none, as lowered.py
    names one."""
    try:
        return signal.Signals(number).name
    except ValueError:
        return str(number)


def parameters_text(variant: Variant, parameters: Message, path: Path) -> Path:
    """The variant's parameters as text, written to `path`, with the header
    that names their message, as the build writes every block's parameters
    (ledare/merged_parameters.py, `write`), for a step that reads the
    message's name from it (`--parameters-text`)."""
    path.write_text(
        f"# proto-message: {variant.message}\n"
        + text_format.MessageToString(parameters)
    )
    return path


def drawing_variant(
    diagram: Diagram, variant: Variant, text: Path, programs: Programs | None = None
) -> list[str]:
    """The words of a `draw` step's command line that give the variant, as
    layout.bzl's actions give them (`_stick_actions`' `common`,
    `_script_actions`' `drawing`), but the diagram's or the script's own:
    the block's label and its name, the PDK, the descriptors, the PDKs, the
    parameters as text, `text`, and in binary, the circuit and the PDK's
    descriptor, and of a diagram, Stick's PDKs' descriptor set and the nets'
    images, from `programs`."""
    given = [
        f"--block={diagram.block}",
        f"--variant={diagram.block.rpartition(':')[2]}",
        f"--pdk={variant.pdk}",
    ]
    if diagram.script:
        return [
            *given,
            f"--script={diagram.path}",
            f"--descriptors={diagram.descriptors}",
            f"--pdks={','.join(diagram.pdks)}",
            f"--parameters-text={text}",
            f"--parameters={variant.parameters}",
            f"--circuit-in={variant.circuit}",
            f"--pdk-descriptor={variant.descriptor}",
        ]
    assert programs is not None
    return [
        *given,
        f"--descriptors={diagram.descriptors}",
        f"--pdks={','.join(diagram.pdks)}",
        f"--pdk-descriptors={programs.pdk_descriptors}",
        f"--parameters-text={text}",
        f"--parameters={variant.parameters}",
        f"--circuit-in={variant.circuit}",
        f"--images={variant.images}",
        f"--pdk-descriptor={variant.descriptor}",
    ]


def children_given(children: ChildCells | None, work: Path) -> list[str]:
    """The `--child-cells` of `children`, as the build gives a drawing its
    children's cells, each "<target>|<path>": each child's Library written
    into `work`, under the target that its source names, "<target>'s
    layout", or its source whole where it names none, as a child drawn in
    this process (`child_cells.drawn`). A LayoutError, naming it, for a
    `work` whose path holds a `|`: the program splits the argument at its
    last `|`, as a target may hold one and no path that the build gives
    does (Sol's re-check of !1379)."""
    if "|" in str(work):
        raise LayoutError(
            f"{work}: a child's cells are written here for the drawing program, "
            "whose `--child-cells` holds no path with a `|`, as no path that the "
            "build gives holds one: draw in a directory whose path holds none"
        )
    given: list[str] = []
    for k, child in enumerate(children or ()):
        path = work / f"child_{k}_cells.binpb"
        path.write_bytes(child.library.SerializeToString(deterministic=True))
        given.append(f"--child-cells={child.source.removesuffix("'s layout")}|{path}")
    return given


def block_outputs(work: Path, choices: bool = True) -> list[str]:
    """The words of the block's own drawing that name what it writes, each
    a file of `work`, in the order that layout.bzl gives them: the GDS, the
    cells, the Drawing, the circuit as drawn and the circuit, what the
    lowering chose, of a diagram (`choices`), and what it drew and the rows
    that it drew on; and, the drawer's own, which no build line holds, the
    request that placed those rows again, where its lowering placed them
    again (`--placed-again`), which `read_drawn` places again."""
    return [
        f"--gds={work / 'drawn.gds'}",
        f"--cells={work / 'cells.binpb'}",
        f"--drawing={work / 'drawing.binpb'}",
        f"--drawn-circuit={work / 'drawn_circuit.binpb'}",
        f"--circuit={work / 'circuit_drawn.binpb'}",
        *([f"--choices={work / 'choices.txtpb'}"] if choices else []),
        f"--drawn={work / 'drawn.binpb'}",
        f"--lowered-rows={work / 'lowered_rows.binpb'}",
        f"--placed-again={work / 'placed_again.binpb'}",
    ]


@dataclass(frozen=True)
class DrawnLayout:
    """A layout that the drawing program drew in a tool's or a test's
    process, as a drawer gives it (`DiagramLayout.drawn`,
    `ScriptLayout.drawn`), read back from what the program wrote, as the
    build's action writes it: the cells' Library (`library`), the golden's
    Drawing (`drawing`) and, of a diagram, what each lowering chose
    (`choices`, each subcell's level by level from the deepest, then the
    block's own, the last); what the lowering drew of the block's own
    layout, in the lowering's own types (`lowered`), and the rows that it
    drew on (`lowered_rows`, the rows' message, None where the steps placed
    none), and those rows in the lowering's own types (`rows`); the rows'
    placement's whole result, as the steps placed them before any lowering
    placed them again, its rings, its rows' boxes and what it drew of each
    device among it, where the drawer placed them (`placed`; None of a
    script's, which its host placed); the block's schematic (`schematic`),
    the layout's rules as the steps placed the rows by them (`tech`,
    `drawn_tech`), and the `Expanded` that it drew (`expanded`). None of it
    is a Python `Layout`'s: the drawer places no rows on one, nor draws
    any."""

    library: cell_pb2.Library
    # The top cell of `library`, with the cells that it places, as Python
    # objects (`cell.from_library`).
    cell: Cell
    drawing: golden_pb2.Drawing
    schematic: Block
    tech: Tech
    expanded: expansion_pb2.Expanded
    lowered: LoweringDrawn
    lowered_rows: Rows | None
    placed: placement_pb2.Placed | None
    choices: tuple[choices_pb2.DiagramChoices, ...] = ()

    @property
    def rows(self) -> LoweredRows | None:
        """The rows as the drawing program drew them, placed again where its
        lowering widened their gaps, in the lowering's own types
        (`rows_of_message` of `lowered_rows`), None where the steps placed
        none."""
        if self.lowered_rows is None:
            return None
        return rows_of_message(self.lowered_rows)

    @property
    def drawn(self) -> dict[str, int]:
        """What was drawn of each device of the top cell, as the Drawing
        holds it (`Layout.drawn`)."""
        return {d.device: d.count for d in self.drawing.devices}

    def _counts(self, kind: str) -> dict[str, int]:
        """What the rows' placement drew of each device of `kind`, the
        field of its result that counts them (`placed`)."""
        assert self.placed is not None, "a drawing whose rows the drawer placed"
        return {c.name: c.count for c in getattr(self.placed, kind)}

    @property
    def fingers(self) -> dict[str, int]:
        """Each transistor's fingers that the rows' placement drew, as its
        result counts them (`Placed.fingers`, `NativeRows.fingers`)."""
        return self._counts("fingers")

    @property
    def strips(self) -> dict[str, int]:
        """Each resistor's strips that the rows' placement drew
        (`Placed.strips`, `NativeRows.strips`)."""
        return self._counts("strips")

    @property
    def plates(self) -> dict[str, int]:
        """Each capacitor's top plates that the rows' placement drew
        (`Placed.plates`, `NativeRows.plates`)."""
        return self._counts("plates")

    @property
    def diodes(self) -> dict[str, int]:
        """Each diode that the rows' placement drew (`Placed.diodes`,
        `NativeRows.diodes`)."""
        return self._counts("diodes")

    def describe(self) -> str:
        """The rows' description, as the Drawing holds it
        (`Layout.describe`)."""
        return self.drawing.description


def _library_and_cell(data: bytes) -> tuple[cell_pb2.Library, Cell]:
    """The cells' Library that the drawing program wrote, and its top cell,
    with the cells that it places, as Python objects."""
    library = cell_pb2.Library.FromString(data)
    return library, from_library(library)


def _choices_of(data: bytes) -> choices_pb2.DiagramChoices:
    """What a drawing's lowering chose, as the drawing program writes it
    (`--choices`, diagram_choices.py's `text_of`)."""
    return text_format.Parse(data.decode(), choices_pb2.DiagramChoices())


def drawn_output[T](path: Path, read: Callable[[bytes], T], name: str) -> T:
    """The drawing program's output at `path` read by `read`, which a drawer
    asked it for: a LayoutError naming it, a fault of Ledare's, where the
    program wrote none or what it wrote doesn't read, never "nothing to
    hold" (Sol's re-check of !1415)."""
    try:
        data = path.read_bytes()
    except FileNotFoundError:
        raise LayoutError(
            f"{name}: the drawing program wrote no {path.name}, which it was asked for"
        ) from None
    try:
        return read(data)
    except (
        DecodeError,
        text_format.ParseError,
        UnicodeDecodeError,
        ValueError,
        KeyError,
    ) as error:
        raise LayoutError(
            f"{name}: the drawing program's {path.name} doesn't read: {error!r}"
        ) from error


def drawn_tech(pdk: Pdk, statements: Path) -> Tech:
    """The layout's rules as the steps placed its rows by them: the PDK's,
    with the rows' figures that the statements that the rows draw by,
    `statements`, a binary `ledare.Statements`, keep at the PDK's least
    (`least_spaces` of "poly" or "diff", `rows_inputs.least_rows`), as the
    Python's `Layout` held them once it had stated them and placed its rows
    (`Layout.state`); a LayoutError where the PDK's rules aren't whole, as
    `Layout` raised the TechError."""
    try:
        tech = Tech(pdk)
    except TechError as error:
        raise LayoutError(str(error)) from error
    return tech.with_least_rows(
        rows_inputs.least_rows_of_message(statements.read_bytes())
    )


def read_drawn(
    directory: Path,
    block: Block,
    tech: Tech,
    rows: Path,
    placed: placement_pb2.Placed | None,
    expanded: Path,
    choices: Sequence[choices_pb2.DiagramChoices] | None = (),
) -> DrawnLayout:
    """The block's own drawing that the program wrote into `directory`, as
    `block_outputs` names its files, read back (`DrawnLayout`), with the
    layout's rules as the steps placed the rows by them (`tech`,
    `drawn_tech`, the rows' statements' options, which hold every
    `least_spaces` of poly or diff: Stick's front end gives each to the
    rows' statements, and a script's host refuses one stated after
    `place_rows`), the rows' placement's whole result where the drawer
    placed them (`placed`), the `Expanded` at `expanded`, and the subcells'
    `choices`, to which the block's own are added, None where the program
    wasn't asked for its choices (a script's drawing). Each output that the
    drawer asked for is the program's to write (`drawn_output`): its cells,
    its Drawing, what its lowering drew (`--drawn`), its choices where
    asked, and the rows that it drew on where the steps placed rows, as the
    rows file that it was given, `rows`, holds some (`--lowered-rows`; the
    program draws native rows of a file that holds them, which it holds its
    own placement to byte for byte, draw_rows.rs's `same_rows`), each of
    the rows that the steps placed among them, as a lowering places them
    again, and the whole of them those that the program's last request to
    place them again places, placed again here through the rows' placement
    (`--placed-again`, `rows_inputs.placed_again`), or, where it sent none,
    those that the steps placed; a drawing that wrote one of them not, or
    not readably, or rows that are none of those, is a fault of Ledare's
    (Sol's review of !1415 and its re-check, and of !1578)."""
    name = block.name
    library, cell = drawn_output(directory / "cells.binpb", _library_and_cell, name)
    given = rows.read_bytes()
    lowered_rows = (
        drawn_output(directory / "lowered_rows.binpb", Rows.FromString, name)
        if given
        else None
    )
    if lowered_rows is not None:
        placed_first = Rows.FromString(given)
        drew = {r.name for r in lowered_rows.rows}
        lacking = [r.name for r in placed_first.rows if r.name not in drew]
        if lacking:
            raise LayoutError(
                f"{name}: the rows that the drawing program drew on "
                f"(--lowered-rows) lack the rows {', '.join(lacking)} that the "
                "steps placed"
            )
        again = directory / "placed_again.binpb"
        if again.exists():
            if rows_inputs.placed_again(again.read_bytes()) != lowered_rows:
                raise LayoutError(
                    f"{name}: the rows that the drawing program drew on "
                    "(--lowered-rows) aren't those that its request to place them "
                    "again places (--placed-again)"
                )
        elif lowered_rows != placed_first:
            raise LayoutError(
                f"{name}: the rows that the drawing program drew on "
                "(--lowered-rows) aren't those that the steps placed, and no "
                "request placed them again (--placed-again)"
            )
    own = (
        ()
        if choices is None
        else (drawn_output(directory / "choices.txtpb", _choices_of, name),)
    )
    return DrawnLayout(
        library,
        cell,
        drawn_output(directory / "drawing.binpb", golden_pb2.Drawing.FromString, name),
        block,
        tech,
        expansion_pb2.Expanded.FromString(expanded.read_bytes()),
        drawn_output(
            directory / "drawn.binpb",
            lambda data: drawn_of_message(lowering_pb2.Drawn.FromString(data)),
            name,
        ),
        lowered_rows,
        placed,
        (*(choices or ()), *own),
    )


def drawn_by_program(
    programs: Programs,
    diagram: Diagram,
    variant: Variant,
    block: Block,
    pdk: Pdk,
    children: ChildCells | None,
    parameters: Message,
    work: Path,
    subcell_depth: int = 1,
    limits: Limits | None = None,
) -> DrawnLayout:
    """The cells' Library of `block` on `pdk` drawn from `diagram` in
    `variant`, given `children`, in `work`, by the build's steps, each
    lowering at `limits`, a build's where None (`limit_words`): as
    `drawn_with_subcells` draws it, each subcell's level by level and then
    the block's own, but each drawing the drawing program's
    (`programs.draw`, `run_drawing`) on the command line that the build's
    action gives it (ledare/layout/layout.bzl, `_diagram_subcell` and
    `_stick_actions`), the rows that it is given placed here as place_rows
    places them, through the same Rust (`placed_rows`), as the expansion
    reads them: no rows are placed or drawn on a Python `Layout`. A
    LayoutError where `programs` has no drawing program."""
    if programs.draw is None:
        raise LayoutError(
            f"{diagram.block}: a stick diagram is drawn in a tool's process by the "
            "drawing program, which these programs lack: give `draw`, "
            "//ledare/layout/draw:draw, as the block's reference does"
        )
    given = Subcells(work / "subcells", work / "parts", work / "source")
    declared, statements = work / "declarations.binpb", work / "statements.binpb"
    declarations(programs, diagram, variant, declared, statements, subcell_depth, given)
    written = levels(given.directory, subcell_depth)
    variant_words = drawing_variant(
        diagram,
        variant,
        parameters_text(variant, parameters, work / "parameters.txtpb"),
        programs,
    )
    child_words = children_given(children, work)
    chose: list[choices_pb2.DiagramChoices] = []
    for level in range(len(written), 0, -1):
        below = work / f"level_{level + 1}_cells"
        for at in written[level - 1]:
            parts = [
                given.directory / f"level_{level + 1}" / name / "part.binpb"
                for name in callees_of(at)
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
            rows = work / f"{part.name}_rows.binpb"
            placed_rows(
                diagram,
                variant,
                at / "declarations.binpb",
                at / "rows_statements.binpb",
                rows,
                children,
                at / "part.binpb",
                called,
            )
            own = Diagram(
                at / "source.stk",
                diagram.descriptors,
                diagram.pdks,
                diagram.block,
                subcell=part.name,
            )
            expanded = work / f"{part.name}_expanded.binpb"
            expand(
                programs,
                own,
                variant,
                rows,
                expanded,
                part=at / "part.binpb",
                callees=parts,
            )
            out = {
                kind: work / f"level_{level}_{kind}" / at.name
                for kind in ("cells", "drawings", "choices")
            }
            for directory in out.values():
                directory.mkdir(parents=True)
            run_drawing(
                programs.draw,
                [
                    "draw",
                    *variant_words,
                    f"--diagram={own.path}",
                    f"--part={at / 'part.binpb'}",
                    *child_words,
                    f"--declarations={at / 'declarations.binpb'}",
                    f"--statements={at / 'rows_statements.binpb'}",
                    f"--rows={rows}",
                    f"--expanded={expanded}",
                    f"--cells={out['cells'] / 'cells.binpb'}",
                    f"--drawing={out['drawings'] / 'drawing.binpb'}",
                    f"--choices={out['choices'] / 'choices.txtpb'}",
                    *(
                        f"--callee={path}|{below / path.parent.name / 'cells.binpb'}"
                        for path in parts
                    ),
                    *limit_words(limits),
                ],
            )
            chose.append(
                drawn_output(
                    out["choices"] / "choices.txtpb", _choices_of, diagram.block
                )
            )
    level_one = work / "level_1_cells"
    level_one.mkdir(exist_ok=True)
    own = Diagram(
        derived_source(given.source), diagram.descriptors, diagram.pdks, diagram.block
    )
    rows = work / "rows.binpb"
    placed = placed_rows(
        diagram,
        variant,
        declared,
        statements,
        rows,
        children,
        subcells=subcells(given.parts, level_one),
    )
    expanded = work / "expanded.binpb"
    expand(programs, own, variant, rows, expanded, subcells=given.parts)
    drawn = work / "drawn"
    drawn.mkdir()
    run_drawing(
        programs.draw,
        [
            "draw",
            *variant_words,
            f"--diagram={given.source}",
            f"--declarations={declared}",
            f"--statements={statements}",
            f"--subcells={given.parts}",
            f"--subcell-cells={level_one}",
            f"--rows={rows}",
            f"--expanded={expanded}",
            *block_outputs(drawn),
            *child_words,
            *limit_words(limits),
        ],
    )
    return read_drawn(
        drawn, block, drawn_tech(pdk, statements), rows, placed, expanded, chose
    )


def callees_of(at: Path) -> list[str]:
    """The subcells that the subcell whose files the front end wrote in `at`
    calls, each named by its marker, `call.<callee>`, sorted, as a
    procedural layout's plan writes them too (ledare/layout/procedural/
    script_layout.py, `drawn_with_subcells`)."""
    return sorted(
        f.name.removeprefix("call.") for f in at.iterdir() if f.name.startswith("call.")
    )


def levels(directory: Path, depth: int) -> list[list[Path]]:
    """The directories of each level's subcells that the front end wrote in
    `directory`, `level_<k>/<def>/`, from level 1 to `depth`, none of a
    level that it has no directory of: a RuntimeError, before any is
    drawn, where the tree isn't whole, a subcell of the deepest level that
    calls another (`call.<callee>`), a callee that the level below lacks, or
    a level beyond `depth`, which the front end never writes, as it refuses
    a call deeper than the block's `subcell_depth`, so that each is a fault
    of Ledare's, as the build's template fails at it (ledare/layout/
    layout.bzl, `_subcells_level`). A procedural layout's plan writes the
    same directories, which its drawing in a process reads so too
    (script_layout.py, `drawn_with_subcells`)."""
    found = [
        sorted(at.iterdir()) if (at := directory / f"level_{level}").is_dir() else []
        for level in range(1, depth + 1)
    ]
    deeper = directory / f"level_{depth + 1}"
    if deeper.is_dir():
        raise RuntimeError(
            f"the front end wrote subcells at level {depth + 1}, beyond the depth "
            f"of {depth} that the drawing draws"
        )
    for level, defs in enumerate(found, start=1):
        below = {at.name for at in found[level]} if level < depth else set()
        for at in defs:
            missing = [c for c in callees_of(at) if c not in below]
            if missing:
                raise RuntimeError(
                    f"the subcell {at.name} of level {level} calls "
                    f"{', '.join(missing)}, but no level of the drawing below it "
                    "holds them"
                )
    return found


def _subcell_drawn(
    programs: Programs,
    diagram: Diagram,
    variant: Variant,
    block: Block,
    pdk: Pdk,
    children: ChildCells | None,
    parameters: Message,
    at: Path,
    work: Path,
    called: Sequence[placement_pb2.Subcell] = (),
    parts: Sequence[Path] = (),
) -> tuple[cell_pb2.Library, choices_pb2.DiagramChoices]:
    """The cells' Library of the subcell whose files the front end wrote in
    `at` (`level_<k>/<def>/`), drawn and finished as its chain's actions
    draw it: of the block's whole circuit, masked by its part, given the
    subcells that it calls, `called`, their parts and cells, which its rows
    of cells place and its finishing flattens, its rows placed of its
    declarations, its derived source expanded on them, given its callees'
    parts' files, `parts`, as the front end wrote them, and drawn, its
    diagnostics naming the subcell; and what its lowering chose, at its
    derived source's lines under its def's name (`chosen`), as its
    drawing's action writes them."""
    part = part_pb2.Part.FromString((at / "part.binpb").read_bytes())
    layout = Layout(block, pdk, children, called, part=part)
    own = Diagram(
        at / "source.stk",
        diagram.descriptors,
        diagram.pdks,
        diagram.block,
        subcell=part.name,
    )
    rows_declared = Declarations.FromString((at / "declarations.binpb").read_bytes())
    native = place(
        layout,
        parameters,
        rows_declared,
        Statements.FromString((at / "rows_statements.binpb").read_bytes()),
        diagram.block,
        part.name,
    )
    rows = work / f"{part.name}_rows.binpb"
    rows.write_bytes(rows_of(native))
    output = work / f"{part.name}_expanded.binpb"
    expand(programs, own, variant, rows, output, part=at / "part.binpb", callees=parts)
    expanded = expansion_pb2.Expanded.FromString(output.read_bytes())
    draw(layout, parameters, native, expanded, own, rows_declared)
    return layout.cell.library(pdk.name), chosen(layout, expanded, own)


def schematic_generator(reference: str) -> Generator[Any]:
    """The schematic generator that `reference`, "module:function",
    names."""
    module, _, attribute = reference.partition(":")
    imported = getattr(importlib.import_module(module), attribute)
    if not isinstance(imported, Generator):
        raise TypeError(f"{reference} is not a schematic generator")
    found: Generator[Any] = imported
    return found


# The reference's prefix, by which ledare/layout/references.py tells a
# diagram's layout from a procedural layout's.
PREFIX = "stick:"

# The reference's fields, in its order; and the one that it carries only
# where a fixture's own program edits what its layout drew (`edited`).
_EDITED = "edited"
_FIELDS = (
    "generator",
    "block",
    "diagram",
    "descriptors",
    "pdks",
    "declarations",
    "expand",
    "pdk_descriptors",
    "draw",
    "subcell_depth",
)


@dataclass
class DiagramLayout:
    """A block's layout drawn from its stick diagram in a tool's or a
    test's process (`child_cells.Drawer`): `schematic`, the block's
    schematic generator, `diagram`, `programs` and the block's
    `subcell_depth`. It draws the variant's files from the schematic and
    the parameters and runs the build's steps on them, each subcell's chain
    and then the block's, its drawings the drawing program's, as the build's
    actions draw it (`drawn_by_program`): its cell (`__call__`) and its
    drawing read back from what the program wrote (`draw`, `drawn`, a
    `DrawnLayout`). A diagram that places blocks, in its rows of cells, is
    given their cells (`child_cells.drawn`, which draws them first in the
    process), which the drawing program is given as the build's actions are
    (`--child-cells`). Cells
    are cached by the parameters, the Pdk's identity and the children's
    cells, so that a copy of a PDK's descriptor, as a test draws with, is a
    PDK of its own, whose cells its own rules draw."""

    schematic: Generator[Any]
    diagram: Diagram
    programs: Programs
    # The block's `subcell_depth`, the levels of its diagram's subcells,
    # which the front end reads (`ledare_block`).
    subcell_depth: int = 1
    # Whether one of Ledare's fixtures edits what its layout drew by a
    # program of its own (`ledare_block`'s `layout_edit`), which its layout
    # action alone runs: then this refuses to draw it, as it would draw
    # another layout (`edited_refusal`).
    edited: bool = False
    _cache: dict[tuple[bytes, int, bytes], tuple[Pdk, Cell]] = field(
        default_factory=dict, repr=False, compare=False
    )

    @property
    def name(self) -> str:
        """The diagram's name, which errors name."""
        return f"{self.diagram.block}'s {self.diagram.name}"

    @staticmethod
    def of(reference: str, locate: Callable[[str], Path] = Path) -> DiagramLayout:
        """The layout that `reference` names, as the build writes it
        (ledare/ledare.bzl, `_drawer_reference`): `stick:` and then
        `field=value` pairs joined by `;`, the block's schematic generator,
        "module:function", its label, its diagram's and its descriptor
        set's paths, its PDKs, joined by commas, Stick's programs' and
        pdk.proto's descriptor set's paths, each path found by `locate`, as
        a test's runfiles find their rlocation paths, the drawing program's
        path, found so too, and its `subcell_depth`, the levels of its
        subcells; and `edited=true` where
        a fixture's own program edits what its layout drew. A ValueError
        where it isn't one."""
        if not reference.startswith(PREFIX):
            raise ValueError(f"{reference} is no stick diagram's layout")
        given: dict[str, str] = {}
        edited = False
        for pair in reference.removeprefix(PREFIX).split(";"):
            key, equals, value = pair.partition("=")
            if pair == f"{_EDITED}=true" and not edited:
                edited = True
                continue
            if not equals or key not in _FIELDS or key in given:
                raise ValueError(f"{reference}: {pair!r} is no field of it")
            given[key] = value
        if set(given) != set(_FIELDS):
            missing = ", ".join(f for f in _FIELDS if f not in given)
            raise ValueError(f"{reference} lacks {missing}")
        if not given["subcell_depth"].isdigit():
            raise ValueError(
                f"{reference}: subcell_depth={given['subcell_depth']} is no number "
                "of levels"
            )
        return DiagramLayout(
            schematic_generator(given["generator"]),
            Diagram(
                locate(given["diagram"]),
                locate(given["descriptors"]),
                tuple(given["pdks"].split(",")),
                given["block"],
            ),
            Programs(
                locate(given["declarations"]),
                locate(given["expand"]),
                locate(given["pdk_descriptors"]),
                locate(given["draw"]),
            ),
            int(given["subcell_depth"]),
            edited,
        )

    def __call__(
        self, parameters: Message, pdk: Pdk, children: ChildCells | None = None
    ) -> Cell:
        """The cell drawn from `parameters` on `pdk`, given `children`, by
        the drawing program, as the build's actions draw it (`library`),
        once for each set of children's cells, which a parent's cell is
        drawn from too: every call is checked as `draw` checks it, a drawn
        cell or not."""
        self._refuse_edited(pdk)
        self._check(self.schematic(parameters, pdk), children)
        key = (
            parameters.SerializeToString(deterministic=True),
            id(pdk),
            children_digest(children),
        )
        entry = self._cache.get(key)
        if entry is None:
            entry = (pdk, from_library(self.library(parameters, pdk, children)))
            self._cache[key] = entry
        return entry[1]

    def library(
        self, parameters: Message, pdk: Pdk, children: ChildCells | None = None
    ) -> cell_pb2.Library:
        """The cells' Library drawn afresh from the diagram at `parameters`
        on `pdk`, given `children`, as `drawn` draws it."""
        return self.drawn(parameters, pdk, children).library

    def draw(
        self, parameters: Message, pdk: Pdk, children: ChildCells | None = None
    ) -> DrawnLayout:
        """The layout drawn afresh from the diagram at `parameters` on
        `pdk`, and finished, given `children`, the cells of the blocks that
        its schematic places, as `drawn` draws it: a LayoutError, naming
        what to pass, for a schematic that places blocks without the cells
        of each of their modules."""
        return self.drawn(parameters, pdk, children)

    def drawn(
        self,
        parameters: Message,
        pdk: Pdk,
        children: ChildCells | None = None,
        *,
        limits: Limits | None = None,
    ) -> DrawnLayout:
        """The layout drawn afresh by the build's steps, the drawing
        program's drawings among them, and read back from what it wrote
        (`drawn_by_program`): its subcells first, level by level, then the
        block, with what the lowering drew, for a tool or a test that
        inspects the routes; each lowering at `limits`, a tool's or a
        test's, a build's where None."""
        self._refuse_edited(pdk)
        # The schematic's block, whose instances' blocks the rows of cells
        # flatten (`Block.instance`), as the draw step's `Block.of_package`.
        block = self.schematic(parameters, pdk)
        self._check(block, children)
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            variant = variant_files(block, pdk, parameters, work, self.schematic.name)
            return drawn_by_program(
                self.programs,
                self.diagram,
                variant,
                block,
                pdk,
                children,
                parameters,
                work,
                self.subcell_depth,
                limits,
            )

    def _refuse_edited(self, pdk: Pdk) -> None:
        """A LayoutError where a fixture's own program edits what the
        layout drew (`edited`), which this process doesn't run."""
        if self.edited:
            raise LayoutError(edited_refusal(self.diagram.block, pdk.name))

    def _check(self, block: Block, children: ChildCells | None) -> None:
        """A LayoutError, naming what to pass, where `children` lack the
        cells of a module that `block` places (`missing_children`)."""
        missing = missing_children(block, children)
        if missing:
            raise LayoutError(
                f"{self.diagram.block}: {block.name} places {', '.join(missing)}, "
                "whose cells a stick diagram drawn in a tool's process is given, "
                "as the build gives its draw step the cells that the children's "
                "layout actions drew: pass `children`, the children's cells drawn "
                "first (ledare.layout.child_cells.drawn, by the layouts of the "
                "children that the block's target declares)"
            )


def edited(reference: str) -> bool:
    """Whether `reference`, a layout's as the build writes it, is of a
    diagram that a fixture's own program edits after it is drawn
    (`DiagramLayout.edited`), with no file read."""
    return reference.startswith(PREFIX) and f"{_EDITED}=true" in reference.removeprefix(
        PREFIX
    ).split(";")


def edited_refusal(block: str, pdk: str) -> str:
    """Why a tool refuses to draw `block`'s layout on `pdk` in its process:
    one of Ledare's fixtures, whose own program edits what its diagram drew
    (`ledare_block`'s `layout_edit`), which only its layout action runs."""
    return (
        f"{block}: its layout on {pdk} is its stick diagram's drawing edited by "
        "the fixture's own program (`layout_edit`), which only its layout action "
        "runs, so a drawing in this process would check another layout: read "
        f"what {block}_{pdk}_layout drew, and its checks, by `bazel build` or "
        f"`bazel test` of {block}_{pdk}_layout and the targets that read it "
        "(decisions/blocks.md, \"One of Ledare's fixtures, under //ledare/tests, "
        'may edit what its stick diagram drew, ...")'
    )


def missing_children(block: Block, children: ChildCells | None) -> list[str]:
    """The modules that `block` places whose cells `children` lack, sorted:
    those that a parent drawn in a tool's process, from its diagram or its
    script, is to be given, as the build gives its actions the cells that
    the children's layout actions drew."""
    given = {c.library.top for c in children or ()}
    return sorted({b.name for b in block.blocks.values()} - given)


def children_digest(children: ChildCells | None) -> bytes:
    """What of `children` a parent's cell is drawn from, for its cache: the
    SHA-256 of their Libraries' bytes, in a fixed order, however they were
    given. Not their sources: the drawing program names a child by its
    source, its `--child-cells` target, only in its refusals' words and in
    what it read, never in a cell that it draws, so two sources of one
    Library draw one cell (Sol's review of !1379)."""
    libraries = sorted(
        c.library.SerializeToString(deterministic=True) for c in children or ()
    )
    digest = hashlib.sha256()
    for library in libraries:
        digest.update(len(library).to_bytes(8, "little"))
        digest.update(library)
    return digest.digest()
