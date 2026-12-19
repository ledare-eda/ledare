# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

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
   crate derives from the schematic's intents and the statements, and
   writes the placed rows (rows/placed.proto's `Rows`);
3. `expand`: Stick's expansion, `stick_expand`, on those rows: the graph,
   its statements, the cell's abutting edges, its pins' places and each
   name's provenance;
4. `draw`: the drawing program (ledare/layout/draw), which places the
   rows again as step 2 placed them, a row of cells' cells as instances of
   the layout's cell, states the expansion's statements, edges and pins,
   lowers the graph once, through the lowering's program, and finishes the
   layout, then writes what every layout action writes.

A diagram's subcells (stick_format.md, "Subcells") are drawn by chains of
their own: the front end, given `Subcells`, writes each one's files, at its
level, and the block's own declarations of its derived source, and the
build chains each subcell's rows, expansion (`expand` given its `part`)
and drawing, of the block's whole circuit masked by its part, from those
files alone and the parts and cells of the subcells that it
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
`DiagramLayout` (ledare/layout/drawers/diagram_drawer.py), which the build
names to it by a reference (`DiagramLayout.of`,
ledare/layout/references.py), and which stands after stick/, as stick/'s
code may not depend on it; the steps that it runs are here, a diagram's
subcells drawn first, level by level, then the block, at a depth given
(`drawn_by_program`).
"""

from __future__ import annotations

import os
import signal
import subprocess
import sys
import time
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from google.protobuf import descriptor_pb2, message_factory, text_format
from google.protobuf.message import Message

from ledare.circuit import devices as circuit_devices
from ledare.circuit.net_images import images
from ledare.layout import cell_pb2
from ledare.layout.errors import LayoutError
from ledare.layout.model import part_pb2
from ledare.layout.routing.lowering import lowering_pb2
from ledare.layout.routing.lowering.failures import (
    OpenChoices,
    OpenPair,
)
from ledare.layout.routing.lowering.messages import drawn_of_message
from ledare.layout.routing.lowering.metric import (
    CENTRE,
    FRAME,
    ROW,
    BoxDependent,
    ConstraintError,
    Unanchored,
    WorkLimit,
    point_of,
)
from ledare.layout.routing.lowering.results import Drawn as LoweringDrawn
from ledare.layout.routing.lowering.results import Unproven
from ledare.layout.rows import placement_pb2
from ledare.layout.stick import choices_pb2
from ledare.layout.stick.expansion import expansion_pb2
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural import declarations_pb2
from ledare.schematic.schematic import Block

# The stages at which a diagram fails with a DiagramError, in order: the
# lowering after them fails with its own errors, which the drawing program
# locates at the diagram's places (draw/failure_words.rs).
STAGES = ("declarations", "placement", "expansion")

# The lowering's failures whose records name the graph's things, which
# `placed` places: a conflict, an unproven separation, unanchored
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
    a drawer in a tool's process too (drawers/diagram_drawer.py,
    `DiagramLayout.__call__`), None where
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
    # drawing program draws in its script mode (ledare/layout/draw/, run by
    # ledare/layout/drawers/script_drawer.py).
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
    bindings: Path | None = None

    @property
    def flag(self) -> str:
        """Its `--variant`."""
        files = (self.parameters, self.circuit, self.images, self.descriptor)
        return "--variant=" + ":".join([self.name, self.pdk, *map(str, files)])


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
    names (stated_parameters.rs's `parameters_single_cuts`)."""
    files = _FILE_SET.FromString(descriptors.read_bytes())
    # Each file once, in a pool of their own.
    unique = {file.name: file for file in files.file}
    classes = message_factory.GetMessages(list(unique.values()))
    if message not in classes:
        raise ValueError(f"{descriptors} has no message {message}")
    found = classes[message]()
    found.ParseFromString(data)
    return found


class Stopped(RuntimeError):
    """A program of a diagram's steps stopped at the deadline that a tool
    gave it (`bounded`'s `deadline`, in seconds of wall-clock time), with every
    process that it started, as nothing else bounds a run outside Bazel:
    what it was, in words, and the deadline (`deadline`)."""

    def __init__(self, deadline: float, what: str) -> None:
        super().__init__(
            f"{what} was stopped at its deadline, {deadline:g} s of wall-clock time"
        )
        self.deadline = deadline


def bounded(
    argv: list[str], deadline: float | None, what: str
) -> subprocess.CompletedProcess[str]:
    """`argv` run to its end, its output captured: as `subprocess.run` runs
    it where `deadline` is None; else in a session of its own, so that at
    the deadline, in seconds of wall-clock time, or where this process is
    interrupted, it is stopped with every process that it started
    (`_stop`), at the deadline a `Stopped` that names it as `what`. No
    `with` holds the process, whose exit waits for it however long: where
    its group refuses the signal and doesn't go within `_stop`'s bounded
    waits, `_stop` raises, and nothing waits for it after."""
    if deadline is None:
        return subprocess.run(argv, capture_output=True, text=True, check=False)
    process = subprocess.Popen(
        argv,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        start_new_session=True,
    )
    try:
        out, said = process.communicate(timeout=deadline)
    except subprocess.TimeoutExpired:
        _stop(process)
        raise Stopped(deadline, what) from None
    except BaseException:
        _stop(process)
        raise
    return subprocess.CompletedProcess(argv, process.returncode, out, said)


# How long a stop whose signal its group refused waits for the program to
# exit, and then for its group to be gone, in seconds (`_gone`).
_GONE = 1.0


def _stop(process: subprocess.Popen[str]) -> None:
    """`process`, which leads a session of its own, killed with every
    process of its group, and waited for, its output read to its end. A
    group that is gone has nothing left to kill. A group that refuses the
    signal (EPERM) has its pipes closed, unread, as a process that the
    signal didn't reach, of the group or one of its own, may hold them
    open. Darwin refuses to signal a group whose processes have all
    exited, unwaited for, as where the deadline passes as the program
    exits: such a group is gone once the program is waited for (`_gone`).
    The refusal of any other group is raised, so that no wait on a process
    that the signal can't reach holds the run."""
    try:
        os.killpg(process.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    except PermissionError:
        for pipe in (process.stdout, process.stderr):
            if pipe is not None:
                pipe.close()
        if _gone(process):
            return
        raise
    process.communicate()


def _gone(process: subprocess.Popen[str]) -> bool:
    """Whether `process` exits within `_GONE` seconds, waited for, and its
    group is then gone within `_GONE` seconds more: a probe of the group,
    a signal of none (0), finds no process in it. Until the system waits
    for a group's other exited processes, the probe is refused too."""
    try:
        process.wait(timeout=_GONE)
    except subprocess.TimeoutExpired:
        return False
    end = time.monotonic() + _GONE
    while True:
        try:
            os.killpg(process.pid, 0)
        except ProcessLookupError:
            return True
        except PermissionError:
            pass
        if time.monotonic() >= end:
            return False
        time.sleep(0.01)


def _run(
    program: Path,
    diagram: Diagram,
    programs: Programs,
    variant: Variant,
    *flags: str,
    deadline: float | None = None,
) -> subprocess.CompletedProcess[str]:
    """`program`, one of Stick's, on `diagram` in `variant`, with `flags`
    after its own, stopped at `deadline` where a tool gives one (`bounded`); a
    RuntimeError where its inputs don't read (exit 2)."""
    found = bounded(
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
        deadline,
        f"`{program.name}` on {diagram.path.name}",
    )
    if found.returncode not in (0, 1):
        raise RuntimeError(f"{program.name} on {diagram.path}: {found.stderr}")
    return found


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
    deadline: float | None = None,
    allow_unpinned_ports: bool = False,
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
    so. A tool's `deadline` stops the front end there (`bounded`)."""
    flags = [
        f"--output={output}",
        f"--statements={statements}",
        f"--subcell-depth={subcell_depth}",
    ]
    if subcells is not None:
        flags += [f"--subcells={subcells.directory}", f"--source={subcells.source}"]
    if allow_unpinned_ports:
        flags.append("--allow-unpinned-ports")
    ran = _run(
        programs.declarations, diagram, programs, variant, *flags, deadline=deadline
    )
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
    deadline: float | None = None,
    allow_unpinned_ports: bool = False,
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
    them (`--part`, `--callee`, `--subcells`). A tool's `deadline` stops it
    there (`bounded`)."""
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
        *(("--allow-unpinned-ports",) if allow_unpinned_ports else ()),
        deadline=deadline,
    )
    if ran.returncode:
        raise DiagramError("expansion", diagram.block, ran.stdout, diagram.subcell)
    if ran.stdout:
        sys.stdout.write(ran.stdout)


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


@dataclass(frozen=True)
class Placed:
    """A name of a lowering's failure's at its place in the diagram, as a
    report holds it (the draw report's `Outcome.places`): the name, its
    place, and where its range starts, its line and its column, from 1, the
    column in characters."""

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


def placed(
    error: ValueError, diagram: Diagram, expanded: expansion_pb2.Expanded
) -> tuple[Placed, ...]:
    """The names of `error`'s records that the drawing program places, each
    with its place and its line and column, in the order first named, as a
    report holds them for a reader that points at the text (the draw
    report's `Outcome.places`): none of a failure that names nothing placed,
    or of another kind (`LOCATED`)."""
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
    module = schematic.module
    port_names = {port.name for port in module.ports}
    net_pin_counts: dict[str, int] = {}
    for device in module.netlist.devices:
        for _, net in circuit_devices.terminals(device):
            net_pin_counts[net] = net_pin_counts.get(net, 0) + 1
    for inst in module.netlist.instances:
        for conn in inst.connections:
            net_pin_counts[conn.net] = net_pin_counts.get(conn.net, 0) + 1
    is_manufacturable = not schematic.ideal

    group_order: list[str] = []
    last_group: str | None = None
    port_bindings: list[declarations_pb2.PortBinding] = []
    for port in module.ports:
        if port.group and last_group != port.group:
            group_order.append(port.group)
            last_group = port.group
        elif not port.group:
            last_group = None
        is_no_connect = port.name in schematic.no_connect_ports or (
            is_manufacturable
            and not schematic.no_connect_ports
            and net_pin_counts.get(port.name, 0) == 0
        )
        port_bindings.append(
            declarations_pb2.PortBinding(
                name=port.name,
                no_connect=is_no_connect,
                group=port.group,
            )
        )
    instance_bindings: list[declarations_pb2.InstanceBinding] = []
    for inst in sorted(module.netlist.instances, key=lambda item: item.name):
        declared_open = schematic.open_pins.get(inst.name)
        if declared_open is not None:
            open_pins = [
                declarations_pb2.OpenPin(pin=pin, net=net) for pin, net in declared_open
            ]
        elif is_manufacturable and not schematic.open_pins:
            open_pins = [
                declarations_pb2.OpenPin(pin=conn.port, net=conn.net)
                for conn in sorted(inst.connections, key=lambda item: item.port)
                if conn.net not in port_names and net_pin_counts.get(conn.net, 0) == 1
            ]
        else:
            open_pins = []
        instance_bindings.append(
            declarations_pb2.InstanceBinding(
                name=inst.name,
                child_field=schematic.child_fields.get(inst.name, ""),
                open_pins=open_pins,
            )
        )
    bindings_msg = declarations_pb2.SchematicBindings(
        module=module.name,
        ports=port_bindings,
        port_group_order=group_order,
        instances=instance_bindings,
    )
    written = {
        "parameters": parameters.SerializeToString(deterministic=True),
        "circuit": package.SerializeToString(deterministic=True),
        "images": images(package, schematic.module.name).SerializeToString(
            deterministic=True
        ),
        "descriptor": pdk.descriptor.SerializeToString(deterministic=True),
        "bindings": bindings_msg.SerializeToString(deterministic=True),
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
        bindings=work / "bindings.binpb",
    )


def drawn_before_refusal(
    work: Path,
) -> tuple[LoweringDrawn | None, choices_pb2.DiagramChoices | None]:
    """What the drawing program wrote into `work`, as `block_outputs`
    (drawers/diagram_drawer.py) names its files, of a layout that it refused once its lowering drew, at
    `finish` or at its choices, where its caller asked for its record
    (`--failure`): what its lowering drew and, of `finish`'s refusal, what it
    chose, in the diagram's names, None of each that it didn't write."""
    drawn, chose = work / "drawn.binpb", work / "choices.txtpb"
    return (
        drawn_of_message(lowering_pb2.Drawn.FromString(drawn.read_bytes()))
        if drawn.exists()
        else None,
        choices_of(chose.read_bytes()) if chose.exists() else None,
    )


def choices_of(data: bytes) -> choices_pb2.DiagramChoices:
    """What a drawing's lowering chose, as the drawing program writes it
    (`--choices`, diagram_choices.py's `text_of`)."""
    return text_format.Parse(data.decode(), choices_pb2.DiagramChoices())


def callees_of(at: Path) -> list[str]:
    """The subcells that the subcell whose files the front end wrote in `at`
    calls, each named by its marker, `call.<callee>`, sorted, as a
    procedural layout's plan writes them too (ledare/layout/drawers/
    script_drawer.py, `drawn_by_program`)."""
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
    (drawers/script_drawer.py, `drawn_by_program`)."""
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
