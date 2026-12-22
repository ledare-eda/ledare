# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block's stick diagram drawn in a tool's or a test's process
(`DiagramLayout`), by the same steps as the build's chain of actions
(ledare/layout/stick/diagram.py): Stick's programs and the drawing program
run as processes of their own, each given by its path (`Programs`), the
rows placed in the process by the build's rows step (`placed_rows`), and the
drawing read back from what the program wrote (`read_drawn`,
`DrawnLayout`); where the program fails, its record of the failure raised
each part apart (`run_drawing`). The build names a block's diagram to a
tool by a reference (`DiagramLayout.of`, ledare/layout/references.py); a
parent's diagram is given its children's cells, which the tool draws first,
as the build's draw step is given those that its children's layout actions
drew; and a diagram's subcells are drawn first, level by level, then the
block, at the depth that the reference gives (`drawn_by_program`).

The drawers stand after stick/ and procedural/, whose steps they run, and
depend on no target of draw/, whose program their callers give them
(proposals/done/layout_in_rust.md, "Where today's files go").
"""

from __future__ import annotations

import ast
import builtins
import hashlib
import importlib
import math
import os
import signal
import subprocess
import sys
import tempfile
from collections.abc import Callable, Iterable, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from google.protobuf import text_format
from google.protobuf.message import DecodeError, Message

from ledare import block as block_lib
from ledare.layout import cell_pb2, golden_pb2
from ledare.layout.cell import Cell, from_library
from ledare.layout.child_cells import (
    ChildCell,
    ChildCells,
    effective_target_label,
    verify_block_bindings_digest,
)
from ledare.layout.draw_failure_pb2 import DrawFailure
from ledare.layout.errors import LayoutError, ProgramError
from ledare.layout.model import part_pb2
from ledare.layout.routing.lowering import lowering_pb2
from ledare.layout.routing.lowering.messages import (
    drawn_of_message,
    error_of_message,
    limits_of_message,
    room_of_message,
)
from ledare.layout.routing.lowering.metric import Room
from ledare.layout.routing.lowering.results import Drawn as LoweringDrawn
from ledare.layout.routing.lowering.results import Limits
from ledare.layout.routing.lowering.rows import Rows as LoweredRows
from ledare.layout.routing.lowering.rows_messages import rows_of_message
from ledare.layout.rows import inputs as rows_inputs
from ledare.layout.rows import placement_pb2
from ledare.layout.rows.placed_pb2 import Rows
from ledare.layout.stick import choices_pb2
from ledare.layout.stick import diagram as stick_diagram
from ledare.layout.stick.expansion import expansion_pb2
from ledare.layout.tech import Tech, TechError
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block, Generator


def placed_rows(
    diagram: stick_diagram.Diagram,
    variant: stick_diagram.Variant,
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
    places a script's (drawers/script_edits.py). Where they can't be
    placed, what the Python's `place`, or a script's `placed`, raised of
    it, from the parts of the refusal, never from its words
    (`rows_refused`)."""
    child_list = list(children or ())
    has_bindings = any(
        c.field is not None
        or c.physical_interface is not None
        or c.expected_identity is not None
        for c in child_list
    )
    child_bindings = (
        [
            (
                c.field or "",
                effective_target_label(c) or c.source.removesuffix("'s layout"),
                c.physical_interface.SerializeToString(deterministic=True)
                if c.physical_interface is not None
                else None,
                c.expected_identity.SerializeToString(deterministic=True)
                if c.expected_identity is not None
                else None,
            )
            for c in child_list
        ]
        if has_bindings
        else []
    )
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
        cells=[c.library.SerializeToString(deterministic=True) for c in child_list],
        part=part.read_bytes() if part is not None else None,
        subcells=[
            (
                s.part.SerializeToString(deterministic=True),
                s.cells.SerializeToString(deterministic=True),
            )
            for s in subcells
        ],
        bindings=variant.bindings.read_bytes()
        if variant.bindings is not None
        else None,
        child_bindings=child_bindings,
        subcell_interfaces=[
            s.interface.SerializeToString(deterministic=True)
            if s.HasField("interface")
            else None
            for s in subcells
        ],
    )
    if isinstance(found, rows_inputs.RowsRefusal):
        raise rows_refused(found, diagram)
    output.write_bytes(found.rows)
    return found.placed


def rows_refused(
    refusal: rows_inputs.RowsRefusal, diagram: stick_diagram.Diagram
) -> Exception:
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
        return stick_diagram.DiagramError(
            "placement", block, refusal.words, refusal.subcell
        )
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


class DrawingStopped(stick_diagram.Stopped):
    """The drawing program stopped at the deadline that a tool gave it
    (`run_drawing`'s `deadline`, in seconds of wall-clock time), with every
    process that it started, as nothing else bounds a run outside Bazel:
    the deadline, in its words (`deadline`). The steps before it, Stick's
    front end and expansion, stop at a tool's deadline as a
    `stick_diagram.Stopped`, which this is too."""

    def __init__(self, deadline: float) -> None:
        super().__init__(deadline, "the drawing program")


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


def given_limits(given: str) -> Limits:
    """The lowering's limits that a tool's `--limits` gives,
    `WORK,CONFLICTS,BUDGET`, as `limit_words` gives them to the drawing
    program: a work limit and a budget each a positive, finite number, and
    a conflict limit a whole number from 1 to 2^63 - 1, which the lowering's
    program takes; a ValueError that says what isn't."""
    parts = given.split(",")
    if len(parts) != 3:
        raise ValueError(f"{given!r} is not WORK,CONFLICTS,BUDGET, three numbers")
    work, conflicts, budget = parts
    found: list[float] = []
    for name, value in (("work", work), ("budget", budget)):
        try:
            number = float(value)
        except ValueError:
            number = math.nan
        if not (number > 0 and math.isfinite(number)):
            raise ValueError(f"its {name}, {value!r}, is not a positive, finite number")
        found.append(number)
    if not (conflicts.isdecimal() and 0 < int(conflicts) < 2**63):
        raise ValueError(
            f"its conflicts, {conflicts!r}, are not a whole number from 1 to "
            f"{2**63 - 1}"
        )
    return Limits(found[0], int(conflicts), found[1])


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
    Commit d5eedcf6d), never from its words: its refusal, a DrawingRefused of
    its words, and of the lowering's own refusal what they were made from
    (`_refused`); an error that the step didn't catch, its class's
    (`_raised`);
    its SystemExit of a line that it refuses, a RuntimeError of its words;
    and a signal that stops it, or a failure of no record, of an empty one,
    of one that doesn't decode or of one of no kind, a RuntimeError of its
    status and its own words, unread, as a fault of Ledare's, a signal named
    as lowered.py names one that stops the lowering's program (Sol's second
    re-check of commit d5eedcf6d)."""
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
    """`argv`, the drawing program's line, run to its end, its output
    captured, as Stick's steps are run (`stick_diagram.bounded`): where a
    tool gives a `deadline`, in a session of its own, stopped there with
    every process that it started, a DrawingStopped."""
    try:
        return stick_diagram.bounded(argv, deadline, "the drawing program")
    except stick_diagram.Stopped as stopped:
        raise DrawingStopped(stopped.deadline) from None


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


def parameters_text(
    variant: stick_diagram.Variant, parameters: Message, path: Path
) -> Path:
    """The variant's parameters as text, written to `path`, with the
    `# proto-message:` header that names their message, for a step that reads
    the message's name from it (`--parameters-text`)."""
    path.write_text(
        f"# proto-message: {variant.message}\n"
        + text_format.MessageToString(parameters)
    )
    return path


def drawing_variant(
    diagram: stick_diagram.Diagram,
    variant: stick_diagram.Variant,
    text: Path,
    programs: stick_diagram.Programs | None = None,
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
    bindings_word = (
        [f"--schematic-bindings={variant.bindings}"]
        if variant.bindings is not None
        else []
    )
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
            *bindings_word,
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
        *bindings_word,
    ]


def children_given(children: ChildCells | None, work: Path) -> list[str]:
    """The `--child-cells` of `children`, as the build gives a drawing its
    children's cells, each "<target>|<path>": each child's Library written
    into `work`, under the target that its source names, "<target>'s
    layout", or its source whole where it names none, as a child drawn in
    this process (`child_cells.drawn`). A LayoutError, naming it, for a
    `work` whose path holds a `|`: the program splits the argument at its
    last `|`, as a target may hold one and no path that the build gives
    does (Sol's re-check of commit d5eedcf6d)."""
    if "|" in str(work):
        raise LayoutError(
            f"{work}: a child's cells are written here for the drawing program, "
            "whose `--child-cells` holds no path with a `|`, as no path that the "
            "build gives holds one: draw in a directory whose path holds none"
        )
    given: list[str] = []
    child_list = list(children or ())
    for k, child in enumerate(child_list):
        path = work / f"child_{k}_cells.binpb"
        path.write_bytes(child.library.SerializeToString(deterministic=True))
        given.append(f"--child-cells={child.source.removesuffix("'s layout")}|{path}")
    has_bindings = any(
        child.field is not None
        or child.physical_interface is not None
        or child.expected_identity is not None
        for child in child_list
    )
    if has_bindings:
        for k, child in enumerate(child_list):
            field_name = child.field or ""
            target_label = effective_target_label(child) or child.source.removesuffix(
                "'s layout"
            )
            if child.physical_interface is not None:
                if child.expected_identity is None:
                    raise LayoutError(
                        f"{target_label}: a child's physical interface requires a "
                        "producer-supplied expected_identity"
                    )
                iface_path = work / f"child_{k}_interface.binpb"
                iface_path.write_bytes(
                    child.physical_interface.SerializeToString(deterministic=True)
                )
                expected_path = work / f"child_{k}_expected_identity.binpb"
                expected_path.write_bytes(
                    child.expected_identity.SerializeToString(deterministic=True)
                )
                given.append(
                    f"--child-binding=checked|{field_name}|{iface_path}|{expected_path}|{target_label}"
                )
            else:
                given.append(f"--child-binding=legacy|{field_name}|{target_label}")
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
        f"--drawing-bindings={work / 'drawing_bindings.binpb'}",
        f"--authored-interface-out={work / 'authored_interface.binpb'}",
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
    `drawn_tech`), the `Expanded` that it drew (`expanded`), and of a
    diagram's subcells, each one's `Expanded`, in the order of their
    `choices` (`expansions`), so that a choice's names read in its
    expansion's. None of it is a Python
    `Layout`'s: the drawer places no rows on one, nor draws any."""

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
    expansions: tuple[expansion_pb2.Expanded, ...] = ()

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


def drawn_output[T](path: Path, read: Callable[[bytes], T], name: str) -> T:
    """The drawing program's output at `path` read by `read`, which a drawer
    asked it for: a LayoutError naming it, a fault of Ledare's, where the
    program wrote none or what it wrote doesn't read, never "nothing to
    hold" (Sol's re-check of commit afcbb585b)."""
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
    (`allow_min_space` of "poly" or "diff", `rows_inputs.least_rows`), as the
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
    expansions: Sequence[expansion_pb2.Expanded] = (),
) -> DrawnLayout:
    """The block's own drawing that the program wrote into `directory`, as
    `block_outputs` names its files, read back (`DrawnLayout`), with the
    layout's rules as the steps placed the rows by them (`tech`,
    `drawn_tech`, the rows' statements' options, which hold every
    `allow_min_space` of poly or diff: Stick's front end gives each to the
    rows' statements, and a script's host refuses one stated after
    `place_rows`), the rows' placement's whole result where the drawer
    placed them (`placed`), the `Expanded` at `expanded`, and the subcells'
    `choices`, to which the block's own are added, None where the program
    wasn't asked for its choices (a script's drawing), and the subcells'
    `expansions`, in the order of their `choices`. Each output that the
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
    (commit afcbb585b and its re-check, and of commit 9fa4d1a6b)."""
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
        else (
            drawn_output(directory / "choices.txtpb", stick_diagram.choices_of, name),
        )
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
        tuple(expansions),
    )


def drawn_by_program(
    programs: stick_diagram.Programs,
    diagram: stick_diagram.Diagram,
    variant: stick_diagram.Variant,
    block: Block,
    pdk: Pdk,
    children: ChildCells | None,
    parameters: Message,
    work: Path,
    subcell_depth: int = 1,
    limits: Limits | None = None,
    deadline: float | None = None,
) -> DrawnLayout:
    """The cells' Library of `block` on `pdk` drawn from `diagram` in
    `variant`, given `children`, in `work`, by the build's steps, each
    lowering at `limits`, a build's where None (`limit_words`), and each
    run of Stick's front end, its expansion and the drawing program
    stopped at `deadline`, in seconds of wall-clock time, where a tool
    gives one (`stick_diagram.bounded`, `run_drawing`): each
    subcell's level by level and then the block's own, each drawing the
    drawing program's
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
    given = stick_diagram.Subcells(work / "subcells", work / "parts", work / "source")
    declared, statements = work / "declarations.binpb", work / "statements.binpb"
    stick_diagram.declarations(
        programs,
        diagram,
        variant,
        declared,
        statements,
        subcell_depth,
        given,
        deadline=deadline,
    )
    written = stick_diagram.levels(given.directory, subcell_depth)
    variant_words = drawing_variant(
        diagram,
        variant,
        parameters_text(variant, parameters, work / "parameters.txtpb"),
        programs,
    )
    child_words = children_given(children, work)
    chose: list[choices_pb2.DiagramChoices] = []
    made: list[expansion_pb2.Expanded] = []
    for level in range(len(written), 0, -1):
        below = work / f"level_{level + 1}_cells"
        for at in written[level - 1]:
            parts = [
                given.directory / f"level_{level + 1}" / name / "part.binpb"
                for name in stick_diagram.callees_of(at)
            ]
            called: list[placement_pb2.Subcell] = []
            for path in parts:
                callee_dir = below / path.parent.name
                entry = placement_pb2.Subcell(
                    part=part_pb2.Part.FromString(path.read_bytes()),
                    cells=cell_pb2.Library.FromString(
                        (callee_dir / "cells.binpb").read_bytes()
                    ),
                )
                iface_path = callee_dir / "interface.binpb"
                if iface_path.is_file():
                    iface_bytes = iface_path.read_bytes()
                    if iface_bytes:
                        entry.interface.ParseFromString(iface_bytes)
                called.append(entry)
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
            own = stick_diagram.Diagram(
                at / "source.stk",
                diagram.descriptors,
                diagram.pdks,
                diagram.block,
                subcell=part.name,
            )
            expanded = work / f"{part.name}_expanded.binpb"
            stick_diagram.expand(
                programs,
                own,
                variant,
                rows,
                expanded,
                part=at / "part.binpb",
                callees=parts,
                deadline=deadline,
            )
            out = {
                kind: work / f"level_{level}_{kind}" / at.name
                for kind in ("cells", "drawings", "choices", "bindings")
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
                    f"--subcell-interface-out={out['cells'] / 'interface.binpb'}",
                    f"--drawing={out['drawings'] / 'drawing.binpb'}",
                    f"--choices={out['choices'] / 'choices.txtpb'}",
                    f"--drawing-bindings={out['bindings'] / 'drawing_bindings.binpb'}",
                    *(
                        f"--callee={path}|{below / path.parent.name / 'cells.binpb'}|{below / path.parent.name / 'interface.binpb'}"
                        for path in parts
                    ),
                    *limit_words(limits),
                ],
                deadline,
            )
            chose.append(
                drawn_output(
                    out["choices"] / "choices.txtpb",
                    stick_diagram.choices_of,
                    diagram.block,
                )
            )
            made.append(expansion_pb2.Expanded.FromString(expanded.read_bytes()))
    level_one = work / "level_1_cells"
    level_one.mkdir(exist_ok=True)
    own = stick_diagram.Diagram(
        stick_diagram.derived_source(given.source),
        diagram.descriptors,
        diagram.pdks,
        diagram.block,
    )
    rows = work / "rows.binpb"
    placed = placed_rows(
        diagram,
        variant,
        declared,
        statements,
        rows,
        children,
        subcells=stick_diagram.subcells(given.parts, level_one),
    )
    expanded = work / "expanded.binpb"
    stick_diagram.expand(
        programs,
        own,
        variant,
        rows,
        expanded,
        subcells=given.parts,
        deadline=deadline,
    )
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
        deadline,
    )
    return read_drawn(
        drawn, block, drawn_tech(pdk, statements), rows, placed, expanded, chose, made
    )


def schematic_generator(
    reference: str, locate: Callable[[str], Path] = Path
) -> Generator[Any]:
    """The schematic generator that a reference names: the block's
    generator file, by its path, which `locate` finds (ledare/block.py), as
    the build names it; or "module:function", a generator that Python
    makes, as a test of Ledare's names one, which no block has."""
    if reference.endswith(".binpb"):
        return block_lib.load_generator(locate(reference))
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
    diagram: stick_diagram.Diagram
    programs: stick_diagram.Programs
    # The block's `subcell_depth`, the levels of its diagram's subcells,
    # which the front end reads (`ledare_block`).
    subcell_depth: int = 1
    # Whether one of Ledare's fixtures edits what its layout drew by a
    # program of its own (`ledare_block`'s `layout_edit`), which its layout
    # action alone runs: then this refuses to draw it, as it would draw
    # another layout (`edited_refusal`).
    edited: bool = False
    # A tool's deadline, in seconds of wall-clock time, of each run of
    # Stick's front end, its expansion and the drawing program, which every
    # drawing holds to where `drawn` is given none, so that a tool that
    # draws a parent bounds its children's drawings too
    # (framework_tests/private/stick_draw_report.py); None, unbounded, as a
    # test's.
    deadline: float | None = None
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
        `field=value` pairs joined by `;`, its generator file's path, its
        label, its diagram's and its descriptor set's paths, its PDKs,
        joined by commas, Stick's programs' and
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
            schematic_generator(given["generator"], locate),
            stick_diagram.Diagram(
                locate(given["diagram"]),
                locate(given["descriptors"]),
                tuple(given["pdks"].split(",")),
                given["block"],
            ),
            stick_diagram.Programs(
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
        self._check(self.schematic(parameters, pdk), pdk, children)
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
        deadline: float | None = None,
    ) -> DrawnLayout:
        """The layout drawn afresh by the build's steps, the drawing
        program's drawings among them, and read back from what it wrote
        (`drawn_by_program`): its subcells first, level by level, then the
        block, with what the lowering drew, for a tool or a test that
        inspects the routes; each lowering at `limits`, a tool's or a
        test's, a build's where None, and each run of Stick's front end,
        its expansion and the drawing program stopped at `deadline`, a
        tool's, in seconds of wall-clock time, a `stick_diagram.Stopped`
        (of the drawing program a `DrawingStopped`), where given, else at
        the layout's own (`deadline`), as no Bazel timeout bounds a tool
        that a designer runs."""
        self._refuse_edited(pdk)
        # The schematic's block, whose instances' blocks the rows of cells
        # flatten (`Block.instance`), as the draw step's `Block.of_package`.
        block = self.schematic(parameters, pdk)
        self._check(block, pdk, children)
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            variant = stick_diagram.variant_files(
                block, pdk, parameters, work, self.schematic.name
            )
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
                self.deadline if deadline is None else deadline,
            )

    def _refuse_edited(self, pdk: Pdk) -> None:
        """A LayoutError where a fixture's own program edits what the
        layout drew (`edited`), which this process doesn't run."""
        if self.edited:
            raise LayoutError(edited_refusal(self.diagram.block, pdk.name))

    def _check(self, block: Block, pdk: Pdk, children: ChildCells | None) -> None:
        """A LayoutError, naming what to pass, where `children` lack the
        cells of a module that `block` places (`missing_children`) or violate
        child field bindings, checked interface contracts, or PDK rules digests
        (`validate_child_bindings`)."""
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
        validate_child_bindings(block, pdk, children)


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


def validate_child_bindings(
    block: Block, pdk: Pdk, children: ChildCells | None
) -> None:
    """Validates every child instance placed by `block` against `children` on
    `pdk` (including explicit child-field lookup when `children` carries field
    bindings, checked physical interface expectations, and `pdk_rules_digest`)
    before a drawer consults its cache or runs a drawing step."""
    if children is None or not block.blocks:
        return
    pdk_rules_digest = hashlib.sha256(
        pdk.descriptor.SerializeToString(deterministic=True)
    ).hexdigest()
    has_field_bindings = any(c.field for c in children)
    for instance, child_block in block.blocks.items():
        declared_field = block.child_fields.get(instance)
        resolved = children.of_module(
            instance,
            child_block.name,
            pdk.name,
            field=declared_field if (has_field_bindings and declared_field) else None,
            pdk_rules_digest=pdk_rules_digest,
        )
        verify_block_bindings_digest(
            child_block,
            resolved.physical_interface,
            effective_target_label(resolved),
        )


def children_digest(children: Iterable[ChildCell] | None) -> bytes:
    """What of `children` a parent's cell is drawn from, for its cache: the
    SHA-256 of each child's binding and contract identity alongside its
    Library bytes, in a fixed order, however they were given. Includes field
    binding, effective target label (`effective_target_label`), Library bytes,
    PhysicalInterface bytes, and ExpectedInterfaceIdentity bytes with
    length-prefixed framing so renaming a bound field, changing the effective
    target label, attaching or mutating a contract, or changing an expectation
    never collides with a cached drawing. Pure legacy unbound children use an
    empty effective target label so identical unbound libraries from two
    sources still share a cache entry."""
    entries = sorted(
        (
            c.field is not None,
            c.field or "",
            bool(target_label),
            target_label,
            c.library.SerializeToString(deterministic=True),
            c.physical_interface is not None,
            c.physical_interface.SerializeToString(deterministic=True)
            if c.physical_interface is not None
            else b"",
            c.expected_identity is not None,
            c.expected_identity.SerializeToString(deterministic=True)
            if c.expected_identity is not None
            else b"",
        )
        for c in children or ()
        for target_label in (effective_target_label(c),)
    )
    digest = hashlib.sha256()
    for (
        has_field,
        field_name,
        has_target,
        target_label,
        library_bytes,
        has_iface,
        iface_bytes,
        has_expected,
        expected_bytes,
    ) in entries:
        digest.update(
            bytes((int(has_field), int(has_target), int(has_iface), int(has_expected)))
        )
        for payload in (
            field_name.encode("utf-8"),
            target_label.encode("utf-8"),
            library_bytes,
            iface_bytes,
            expected_bytes,
        ):
            digest.update(len(payload).to_bytes(8, "little"))
            digest.update(payload)
    return digest.digest()
