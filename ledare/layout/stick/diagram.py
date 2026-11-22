"""A block's layout drawn from its stick diagram, by the framework's chain
of build actions (proposals/stick_blocks.md, step 3;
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
   instances of the layout's cell (ledare/layout/stick/stick_layout.py),
   the expansion's statements, edges
   and pins stated, the graph lowered once, through routing/lowered.py,
   which runs the lowering's program, and the layout finished; the action
   then writes what a Python layout's action writes
   (ledare/layout/generate.py, `write`).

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
which name the diagram's line, and a conflict of the lowering's with each
thing of the diagram's in it named by its place, through the expansion's
provenance (`located`). No block code runs in any of them: the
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

import hashlib
import importlib
import subprocess
import sys
import tempfile
from collections.abc import Callable, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from google.protobuf import descriptor_pb2, message_factory
from google.protobuf.message import Message

from ledare import units
from ledare.layout import abutment, cell_pb2
from ledare.layout.cell import Cell, Edge
from ledare.layout.child_cells import ChildCells
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.layout import (
    Layout,
    NativeRows,
    parameters_no_matched_enclosures,
    parameters_pins_field,
    parameters_single_cuts,
)
from ledare.layout.routing.graph_messages import graph_of_message
from ledare.layout.routing.lowered import DrawnGraph, apply_lowering, objects_of
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.rows import placement_pb2
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.statements_messages import statement_of_message
from ledare.layout.statements_pb2 import Statements
from ledare.layout.stick.expansion import expansion_pb2
from ledare.layout.stick.frontend import part_pb2
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block, Generator
from ledare.schematic_circuit import images

# The stages at which a diagram fails with a DiagramError, in order: the
# lowering after them fails with its own errors, a conflict located at the
# diagram's places (`located`).
STAGES = ("declarations", "placement", "expansion")


class DiagramError(LayoutError):
    """A layout that its stick diagram can't draw: at `stage`, one of
    `STAGES`, with what fails there at the diagram's places, as the front
    end and the expansion render their diagnostics (`diagnostics`), or the
    rows' error, which names the diagram's line (placement)."""

    def __init__(self, stage: str, block: str, diagnostics: str) -> None:
        self.stage = stage
        self.diagnostics = diagnostics
        said = {
            "declarations": "its stick diagram fails in the variant",
            "placement": "the rows that its stick diagram declares can't be placed",
            "expansion": "Stick's expansion refuses its diagram on the rows placed",
        }[stage]
        super().__init__(f"{block}: {said}:\n{diagnostics.rstrip()}")


@dataclass(frozen=True)
class Programs:
    """Stick's programs and what they read beside a diagram, by their
    paths, as the build gives them: the front end's `stick_declarations`,
    the expansion's `stick_expand`, and pdk.proto's descriptor set, by
    which the front end reads a PDK's layers."""

    declarations: Path
    expand: Path
    pdk_descriptors: Path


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
) -> NativeRows:
    """Step 4, and step 2 where a tool runs the steps in its process
    (`drawn`): the rows that `declared` declares placed on `layout`,
    as `Layout.place_declarations` places them, after the statements that
    the rows draw by, `statements`, and the parameters' matched devices
    that keep their layers' least enclosures are stated. A block on a
    diagram states its single cuts there, and its BUILD gives their reasons
    (decisions/routing.md, "A stick diagram states cuts in the
    forms of today's statements, ..."), so parameters that state any
    (`single_cuts`) are a LayoutError, as are parameters that state their
    pins' places in two fields (`stated_pins`), before anything is placed.
    The rows' errors are a DiagramError at the stage `placement`, each
    naming the diagram's line that declares the row
    (`Declaration.source`). The build's step 2, `place_rows`, places
    them and refuses the parameters alike, in these words. A subcell's own
    drawing (`Layout.part`) reads none of the block's pins' places, as its
    pins stand at no edge of the block's."""
    if layout.part is None:
        stated_pins(parameters, block)
    if parameters_single_cuts(parameters):
        raise LayoutError(
            f"{block}: its parameters state single cuts (`single_cuts`), but it "
            "draws from its stick diagram, which states them itself, their "
            "reasons given in its BUILD (`guideline_declines`' "
            "`redundant_cuts`): remove them from its parameters"
        )
    layout.state(*parameters_no_matched_enclosures(parameters))
    try:
        layout.state(*(statement_of_message(m) for m in statements.statements))
        return layout.place_declarations(declared)
    except ValueError as error:
        raise DiagramError("placement", block, str(error)) from error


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
        raise DiagramError("expansion", diagram.block, ran.stdout)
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
    field, found as a layout generator finds it (`parameters_pins_field`):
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
) -> DrawnGraph:
    """Step 4: `expanded`'s graph lowered once on `layout`, whose rows
    `native` it was expanded on, and the layout finished: the cell's
    abutting edges and its pins' places stated as `Layout.abut` and
    `Layout.pins_at`, which must be those that the parameters state, if
    they state any, as `LayoutGenerator.draw` holds a Python layout's: the
    same ports in the same order, at the same places in nm (`stated_pins`);
    its statements staged with the lowering, on its snapshot, and stated of
    the layout with what it drew (`apply_lowering`'s `statements`); and,
    once the graph is lowered, what the expansion says of the drawn cell
    (`mark`) and of its rows of cells' statements (`cells`).

    Its statements alone are rolled back where the lowering fails: the
    lowering draws on its snapshot, so the layout's statements, rows,
    shapes and least rows stay as they were given, but the edges and the
    pins' places, which the lowering reads, are stated of the layout before
    it lowers, the only writes that precede it, and stay set
    (`Layout._abutting`, `_positions` and `_pins_stated`); staging them too
    is to follow. A failure after the lowering, as a `meet` that the drawn
    cell refuses (`met`), leaves what was applied before it: the routing
    that the lowering drew, with its statements, and, where the expansion
    says so, the fill's mark (`Cell.top_to_bottom`), the layers left open
    (`Layout.leave_open`) and the pins passed through. A conflict of the
    lowering's is raised with each thing of the diagram's in it named by
    its place, and each place's line shown after it (`located`). Gives what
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
    if expanded.abut:
        layout.abut(*_edges(expanded.abut))
    if expanded.pins_at:
        layout.pins_at(expanded.pins_at)
    graph = graph_of_message(expanded.graph)
    # The statements are staged with the lowering, on its snapshot, and
    # stated of the layout with what it drew: a lowering that fails leaves
    # them unstated.
    statements = tuple(statement_of_message(m) for m in expanded.statements)
    try:
        lowered = apply_lowering(
            layout, graph, native.pins, objects_of(native), statements=statements
        )
    except ConstraintError as error:
        raise located(error, diagram, expanded) from None
    mark(layout, expanded)
    cells(layout, expanded, diagram)
    layout.finish()
    return lowered


def cells(layout: Layout, expanded: expansion_pb2.Expanded, diagram: Diagram) -> None:
    """What `expanded` says of the diagram's rows of cells, done on
    `layout` once its graph is lowered, where the rows stand then
    (`Layout.native_rows`), before `finish` checks the cell: each pin that a
    `pass_through` passes (`Expanded.passed`) drawn as a copy of the cell's
    pin, its contact's metal, on the port's net, and pinned as the port,
    as a Python parent pins a placed block's pin; but of a port that the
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
        pins = [native.pins[contact] for contact in contacts]
        edge = edges.get(port)
        if edge is not None:
            pins = [p for p in pins if _at_edge(p.rect, box, edge)] or pins
        for pin in pins:
            layout.add(pin.layer, pin.rect, port)
            layout.pin(port, pin.layer, pin.rect)
    met(layout, expanded, diagram)
    for excluded in expanded.fill_exclusions:
        layout.exclude_fill(*excluded.members, why=excluded.why)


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
    """Each name of `expanded`'s graph by its place in the diagram."""
    return {
        o.name: Place(
            o.start, o.end, o.what, tuple((c.start, c.end) for c in o.callers)
        )
        for o in expanded.provenance
    }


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


def located(
    error: ConstraintError, diagram: Diagram, expanded: expansion_pb2.Expanded
) -> ConstraintError:
    """`error`, a conflict of the lowering's on the graph of `expanded`,
    with each name of the diagram's in its rows named by its place,
    `name (mirror_bank.stk:12:9)`, and after it each of those places, in the
    order first named, with its line and what it is in the diagram's words,
    as the front end renders a diagnostic, after its notes. A name of the
    rows' own, a contact or a tap's rail, has no place and stays as it is."""
    conflict = error.conflict
    if conflict is None:
        return error
    found = places(expanded)
    text = diagram.path.read_bytes()
    # An order's rows name it as their source; one that its client labels,
    # as a diagram labels each by its text, is named by that label in their
    # reasons already, and a script's, which carry none, by their places.
    labelled = {o.name for o in expanded.graph.orders if o.label}
    named: list[str] = []
    for row in conflict.rows:
        for name in (*row.names, row.source):
            if name in found and name not in named and name not in labelled:
                named.append(name)
    if not named:
        return error

    def locate(name: str) -> str:
        place = found.get(name)
        if place is None:
            return name
        return f"{name} ({_at(diagram.name, text, place)})"

    written = "".join(
        shown(diagram.name, text, found[name], f"{name}: {found[name].what}")
        for name in named
    )
    # Located, its notes, which `located` drops, kept before the places.
    said = error.located(locate)
    for note in error.notes:
        said = said.noted(note)
    return said.noted(f"Where the {diagram.writer} writes them:\n{written.rstrip()}")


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
    procedural layout's `Drawn` gives them (script_layout.py)."""

    layout: Layout
    lowered: DrawnGraph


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
    places them through the same Rust."""
    declared, statements = work / "declarations.binpb", work / "statements.binpb"
    declarations(programs, diagram, variant, declared, statements)
    native = place(
        layout,
        parameters,
        Declarations.FromString(declared.read_bytes()),
        Statements.FromString(statements.read_bytes()),
        diagram.block,
    )
    rows = work / "rows.binpb"
    rows.write_bytes(rows_of(native))
    output = work / "expanded.binpb"
    expand(programs, diagram, variant, rows, output)
    expanded = expansion_pb2.Expanded.FromString(output.read_bytes())
    return Drawn(layout, draw(layout, parameters, native, expanded, diagram))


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
    either way."""
    given = Subcells(work / "subcells", work / "parts", work / "source")
    declared, statements = work / "declarations.binpb", work / "statements.binpb"
    declarations(programs, diagram, variant, declared, statements, subcell_depth, given)
    levels = _levels(given.directory, subcell_depth)
    # Each level's subcells, the deepest first, as each template's actions
    # draw them, each given its callees' cells from the level below.
    for level in range(len(levels), 0, -1):
        cells = work / f"level_{level}_cells"
        below = work / f"level_{level + 1}_cells"
        for at in levels[level - 1]:
            parts = [
                given.directory / f"level_{level + 1}" / name / "part.binpb"
                for name in _callees_of(at)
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
            library = _subcell_drawn(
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
    layout = Layout(block, pdk, children, subcells(given.parts, work / "level_1_cells"))
    own = Diagram(
        derived_source(given.source), diagram.descriptors, diagram.pdks, diagram.block
    )
    native = place(
        layout,
        parameters,
        Declarations.FromString(declared.read_bytes()),
        Statements.FromString(statements.read_bytes()),
        diagram.block,
    )
    rows = work / "rows.binpb"
    rows.write_bytes(rows_of(native))
    output = work / "expanded.binpb"
    expand(programs, own, variant, rows, output, subcells=given.parts)
    expanded = expansion_pb2.Expanded.FromString(output.read_bytes())
    return Drawn(layout, draw(layout, parameters, native, expanded, own))


def _callees_of(at: Path) -> list[str]:
    """The subcells that the subcell whose files the front end wrote in `at`
    calls, each named by its marker, `call.<callee>`, sorted."""
    return sorted(
        f.name.removeprefix("call.") for f in at.iterdir() if f.name.startswith("call.")
    )


def _levels(directory: Path, depth: int) -> list[list[Path]]:
    """The directories of each level's subcells that the front end wrote in
    `directory`, `level_<k>/<def>/`, from level 1 to `depth`, none of a
    level that it has no directory of: a RuntimeError, before any is
    drawn, where the tree isn't whole, a subcell of the deepest level that
    calls another (`call.<callee>`), a callee that the level below lacks, or
    a level beyond `depth`, which the front end never writes, as it refuses
    a call deeper than the block's `subcell_depth`, so that each is a fault
    of Ledare's, as the build's template fails at it (ledare/layout/
    layout.bzl, `_subcells_level`)."""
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
            missing = [c for c in _callees_of(at) if c not in below]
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
) -> cell_pb2.Library:
    """The cells' Library of the subcell whose files the front end wrote in
    `at` (`level_<k>/<def>/`), drawn and finished as its chain's actions
    draw it: of the block's whole circuit, masked by its part, given the
    subcells that it calls, `called`, their parts and cells, which its rows
    of cells place and its finishing flattens, its rows placed of its
    declarations, its derived source expanded on them, given its callees'
    parts' files, `parts`, as the front end wrote them, and drawn, its
    diagnostics naming the subcell."""
    part = part_pb2.Part.FromString((at / "part.binpb").read_bytes())
    layout = Layout(block, pdk, children, called, part=part)
    own = Diagram(
        at / "source.stk",
        diagram.descriptors,
        diagram.pdks,
        diagram.block,
        subcell=part.name,
    )
    native = place(
        layout,
        parameters,
        Declarations.FromString((at / "declarations.binpb").read_bytes()),
        Statements.FromString((at / "rows_statements.binpb").read_bytes()),
        diagram.block,
    )
    rows = work / f"{part.name}_rows.binpb"
    rows.write_bytes(rows_of(native))
    output = work / f"{part.name}_expanded.binpb"
    expand(programs, own, variant, rows, output, part=at / "part.binpb", callees=parts)
    expanded = expansion_pb2.Expanded.FromString(output.read_bytes())
    draw(layout, parameters, native, expanded, own)
    return layout.cell.library(pdk.name)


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
# diagram's layout from a layout generator's "module:attribute".
PREFIX = "stick:"

# The reference's fields, in its order.
_FIELDS = (
    "generator",
    "block",
    "diagram",
    "descriptors",
    "pdks",
    "declarations",
    "expand",
    "pdk_descriptors",
    "subcell_depth",
)


@dataclass
class DiagramLayout:
    """A block's layout drawn from its stick diagram in a tool's or a
    test's process, as a layout generator of Python's draws one
    (`child_cells.Drawer`): `schematic`, the block's schematic generator,
    `diagram`, `programs` and the block's `subcell_depth`. It draws the
    variant's files from the schematic and the parameters, runs the build's
    steps on them, each subcell's chain and then the block's
    (`drawn_with_subcells`), and finishes. A diagram that places blocks, in its rows of
    cells, is given their cells, as a layout generator is
    (`child_cells.drawn`, which draws them first in the process): its
    `Layout` is made with them, and its rows of cells find each by its
    module, as the build's draw step finds the cells that its children's
    layout actions drew (stick_layout.py), so the two draw one cell. Cells
    are cached by the parameters and the Pdk's identity, as a layout
    generator's are."""

    schematic: Generator[Any]
    diagram: Diagram
    programs: Programs
    # The block's `subcell_depth`, the levels of its diagram's subcells,
    # which the front end reads (`ledare_block`).
    subcell_depth: int = 1
    _cache: dict[tuple[bytes, int, bytes], tuple[Pdk, Cell]] = field(
        default_factory=dict, repr=False, compare=False
    )

    @property
    def name(self) -> str:
        """The diagram's name, which errors name, as a layout generator's
        function's name names it."""
        return f"{self.diagram.block}'s {self.diagram.name}"

    @staticmethod
    def of(reference: str, locate: Callable[[str], Path] = Path) -> DiagramLayout:
        """The layout that `reference` names, as the build writes it
        (ledare/ledare.bzl, `_drawer_reference`): `stick:` and then
        `field=value` pairs joined by `;`, the block's schematic generator,
        "module:function", its label, its diagram's and its descriptor
        set's paths, its PDKs, joined by commas, Stick's programs' and
        pdk.proto's descriptor set's paths, each path found by `locate`, as
        a test's runfiles find their rlocation paths, and its
        `subcell_depth`, the levels of its subcells. A ValueError where it
        isn't one."""
        if not reference.startswith(PREFIX):
            raise ValueError(f"{reference} is no stick diagram's layout")
        given: dict[str, str] = {}
        for pair in reference.removeprefix(PREFIX).split(";"):
            key, equals, value = pair.partition("=")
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
            ),
            int(given["subcell_depth"]),
        )

    def __call__(
        self, parameters: Message, pdk: Pdk, children: ChildCells | None = None
    ) -> Cell:
        """The cell drawn from `parameters` on `pdk`, given `children`, as
        `draw` draws it, once for each set of children's cells, which a
        parent's cell is drawn from too: every call is checked as `draw`
        checks it, a drawn cell or not."""
        self._check(self.schematic(parameters, pdk), children)
        key = (
            parameters.SerializeToString(deterministic=True),
            id(pdk),
            _children_digest(children),
        )
        entry = self._cache.get(key)
        if entry is None:
            entry = (pdk, self.draw(parameters, pdk, children).cell)
            self._cache[key] = entry
        return entry[1]

    def draw(
        self, parameters: Message, pdk: Pdk, children: ChildCells | None = None
    ) -> Layout:
        """The layout drawn afresh from the diagram at `parameters` on
        `pdk`, and finished, given `children`, the cells of the blocks that
        its schematic places: a LayoutError, naming what to pass, for a
        schematic that places blocks without the cells of each of their
        modules."""
        return self.drawn(parameters, pdk, children).layout

    def drawn(
        self, parameters: Message, pdk: Pdk, children: ChildCells | None = None
    ) -> Drawn:
        """The layout drawn afresh as `draw` draws it, with what the
        lowering drew, for a tool or a test that inspects the routes: its
        subcells first, level by level, then the block, as the build's
        actions draw them (`drawn_with_subcells`)."""
        # The schematic's block, whose instances' blocks the rows of cells
        # flatten (`Block.instance`), as the draw step's `Block.of_package`.
        block = self.schematic(parameters, pdk)
        self._check(block, children)
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            variant = variant_files(block, pdk, parameters, work, self.schematic.name)
            return drawn_with_subcells(
                self.programs,
                self.diagram,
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
        cells of a module that `block` places."""
        given = {c.library.top for c in children or ()}
        missing = sorted({b.name for b in block.blocks.values()} - given)
        if missing:
            raise LayoutError(
                f"{self.diagram.block}: {block.name} places {', '.join(missing)}, "
                "whose cells a stick diagram drawn in a tool's process is given, "
                "as the build gives its draw step the cells that the children's "
                "layout actions drew: pass `children`, the children's cells drawn "
                "first (ledare.layout.child_cells.drawn, by the layouts of the "
                "children that the block's target declares)"
            )


def _children_digest(children: ChildCells | None) -> bytes:
    """What of `children` a parent's cell is drawn from, for its cache: the
    SHA-256 of their Libraries' bytes, in a fixed order, however they were
    given."""
    libraries = sorted(
        c.library.SerializeToString(deterministic=True) for c in children or ()
    )
    digest = hashlib.sha256()
    for library in libraries:
        digest.update(len(library).to_bytes(8, "little"))
        digest.update(library)
    return digest.digest()
