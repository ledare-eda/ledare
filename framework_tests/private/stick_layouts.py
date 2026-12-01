# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The harness that draws the example stick diagrams (stick/*.stk)
end to end, in each declared variant of their blocks
(proposals/done/stick_blocks.md, "The harness"), until a block draws from its
diagram (step 3):

- the rows placed from the diagram's declarations and the statements that
  they draw by, which `stick_declarations` writes for the variant, through
  the build's rows step itself (ledare/layout/drawers/diagram_drawer.py,
  `placed_rows`), at the stage `placement`;
- `stick_expand` on the placed rows (`rows.binpb`), at the stage `expansion`;
- the drawing program (ledare/layout/draw) on the build's line of the
  block's own drawing, as a drawer in a tool's process runs it
  (ledare/layout/drawers/diagram_drawer.py, `drawn_by_program`), at the limits that
  the search gives, a build's where it gives none (`limit_words`): the
  graph lowered, what the lowering drew applied, what the expansion says of
  the cell done and the cell finished, its drawing read back from what the
  program wrote (`DrawnLayout`), at the stages `lowering` and `finish`. A
  refusal is the program's record of it (`DrawingRefused`), at the stage
  that the record's names (`refused_stage`): `lowering` of the lowering,
  `apply`, the expansion's sayings and the choices, `finish` of `finish`,
  the lowering's own refusal located at the diagram's places as the build's
  draw step locates it;
- the cell's DRC and LVS (`check`), as `current_mirror_check_test` checks a
  cell that no block draws, at the stages `drc` and `lvs`.

A variant stops at the first stage that fails, which `Outcome` gives with
what it fails with there, as the failure list pins it
(stick_layouts_failures.py). A variant that `finish` refuses has what its
lowering drew and chose, and one whose choices can't be said what it drew,
which the program writes before it refuses, as the harness asks for its
record, but no cell, as the program writes none of a refused layout, so no
golden entry of it, where the Python's drawing kept its unfinished cell;
none fails there today. The harness's own tests
set no deadline: the program is the build's, whose solves `lower`'s work
limits bound, and Bazel's timeout stops a test that hangs. A tool, which no
Bazel timeout bounds, gives the program one (`draw`'s `deadline`), at which
it fails at `lowering`.
"""

from __future__ import annotations

import importlib
import os
import re
import subprocess
import tempfile
import time
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, field, replace
from pathlib import Path

from google.protobuf.message import Message

from ledare.layout import dummies, gds, turned
from ledare.layout.cell import Shape
from ledare.layout.draw_failure_pb2 import DrawFailure
from ledare.layout.drawers import diagram_drawer
from ledare.layout.geometry import Rect
from ledare.layout.routing.graph import Graph
from ledare.layout.routing.graph_messages import graph_of_message
from ledare.layout.routing.lowering.results import Drawn, Limits
from ledare.layout.rows import placement_pb2
from ledare.layout.stick import choices_pb2
from ledare.layout.stick import diagram as diagram_lib
from ledare.layout.stick.expansion import expansion_pb2
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block, Generator
from ledare.signoff.drc import drc_check
from ledare.signoff.lvs import lvs_check

# The stages at which a variant can fail, in order.
STAGES = ("placement", "expansion", "lowering", "finish", "drc", "lvs")

# A build's limits of the lowering's solves (decisions/routing.md, "Budget
# the metric solve's work in CP-SAT's deterministic time and its conflicts,
# ..."), at which a draw that the search gives none solves.
BUILD_LIMITS = Limits(10.0, 100_000, 110.0)


def _cpu() -> float:
    """The CPU time, in seconds, that this process and the processes that it
    waited for have taken: a stage's programs run as processes of their
    own, the lowering's `lower` among them, whose time is the stage's."""
    times = os.times()
    return times.user + times.system + times.children_user + times.children_system


# The schematic generator, module:attribute of blocks, of each diagram's
# block, which draws from its own diagram and has no layout generator of
# Python's (proposals/done/stick_blocks.md, steps 4 and 5).
SCHEMATICS = {
    "buck_stage": "buck_stage.buck_stage:buck_stage",
    "current_dac": "current_dac.current_dac:current_dac",
    "current_mirror": "current_mirror.current_mirror:current_mirror",
    "double_tail": "double_tail.double_tail:double_tail",
    "folded_cascode": "folded_cascode.folded_cascode:folded_cascode",
    "inverter": "inverter.inverter:inverter",
    "miller_ota": "miller_ota.miller_ota:miller_ota",
    "mirror_bank": "mirror_bank.mirror_bank:mirror_bank",
    "ota": "ota.ota:ota",
    "ota_low_offset": "ota.ota:ota",
    "power_switch": "power_switch.power_switch:power_switch",
    "preamp": "preamp.preamp:preamp",
    "rc_lowpass": "rc_lowpass.rc_lowpass:rc_lowpass",
    "resistor_preamp": "resistor_preamp.resistor_preamp:resistor_preamp",
    "strongarm": "strongarm.strongarm:strongarm",
    "voltage_divider": "voltage_divider.voltage_divider:voltage_divider",
}


@dataclass(frozen=True)
class Diagram:
    """A block's diagram and its schema, as `stick_check` reads them: the
    diagram, the descriptors of its block's parameters, their message's
    full name and the block's PDKs, by their paths."""

    block: str
    path: str
    descriptors: str
    message: str
    pdks: str

    @staticmethod
    def parse(given: str) -> Diagram:
        """Of `block:diagram:descriptors:message:pdks`."""
        block, path, descriptors, message, pdks = given.split(":")
        return Diagram(block, path, descriptors, message, pdks)

    def located(self, find: Callable[[str], str]) -> Diagram:
        """With its files' paths `find` gives of theirs, as a test's
        runfiles give their rlocation paths'."""
        return replace(self, path=find(self.path), descriptors=find(self.descriptors))


@dataclass(frozen=True)
class Variant:
    """A block's declared variant on a PDK, with its diagram's declarations
    there and the statements that its rows draw by, and the files that
    `stick_expand` reads of it, by their paths."""

    block: str
    name: str
    pdk: str
    declarations: str
    statements: str
    parameters: str
    circuit: str
    images: str
    descriptor: str

    @staticmethod
    def parse(given: str) -> Variant:
        """Of
        `block:name:pdk:declarations:statements:parameters:circuit:images:pdk`,
        the last four the variant's files as `stick_check` takes them."""
        return Variant(*given.split(":"))

    def located(self, find: Callable[[str], str]) -> Variant:
        """With its files' paths `find` gives of theirs, as a test's
        runfiles give their rlocation paths'."""
        return replace(
            self,
            declarations=find(self.declarations),
            statements=find(self.statements),
            parameters=find(self.parameters),
            circuit=find(self.circuit),
            images=find(self.images),
            descriptor=find(self.descriptor),
        )

    @property
    def key(self) -> tuple[str, str]:
        """The variant and its PDK, which the failure list is keyed by."""
        return (self.name, self.pdk)

    @property
    def label(self) -> str:
        return f"{self.name} on {self.pdk}"


@dataclass(frozen=True)
class Programs:
    """The programs that the harness runs, and what they read beside a
    variant's files, by their paths: the expansion's, pdk.proto's descriptor
    set, and the drawing program, which lowers and finishes, None where only
    the expansion runs (`draw`'s `lower`)."""

    stick_expand: str
    pdk_descriptors: str
    draw: str | None = None


@dataclass
class Outcome:
    """How far a variant drew: the stage that it failed at, None where it
    passed every stage drawn, and what it failed with there, as the
    failure list pins it, and the exception that it raised there, where it
    raised one (`error`); how long each stage took, in seconds, and how
    much CPU time (`cpu`), its programs' included, the drawing program's one
    run the stage `lowering`'s, `finish` within it; and what the stages
    made, for the goldens, the comparison and the draw report
    (stick_draw_report.py): its graph, the rows' pins and the `Expanded`,
    from the expansion on, the expansion as text (`expansion`), and of a
    drawing, what the drawing program drew (`layout`, a `DrawnLayout`) and
    what its lowering drew (`lowered`, `--drawn`). The lowering's own
    refusal fails with its words, which locate the graph's things at the
    diagram's places as the build's draw step does, after its class's
    name, with those places (`places`), and its `error` is the lowering's
    failure, of plain values, as the program's record holds it, whose
    kind and limit the report reads. Another refusal fails with its words
    after the name of the class that the Python raised it as, as the
    record names it, LayoutError where it names none (`refusal_class`). A
    drawing gives what its lowering chose, in the diagram's names, as the
    build's draw step writes them (`--choices`, `choices`). And the limits
    that the lowering solved at (`limits`): of a refusal, those that the
    program's record names; of a drawing, those that the program was given,
    a build's where none, at which it solves; None where nothing was
    lowered. A refusal at `finish` keeps what its lowering drew and chose
    (`lowered`, `choices`), and one of its choices what it drew, but neither
    has a cell."""

    variant: Variant
    stage: str | None = None
    failure: str = ""
    error: BaseException | None = None
    times: dict[str, float] = field(default_factory=dict)
    cpu: dict[str, float] = field(default_factory=dict)
    layout: diagram_drawer.DrawnLayout | None = None
    graph: Graph | None = None
    pins: Mapping[str, Shape] = field(default_factory=dict)
    expansion: str = ""
    expanded: expansion_pb2.Expanded | None = None
    lowered: Drawn | None = None
    limits: Limits | None = None
    # Of a failed lowering whose records name the graph's things, each name
    # that its failure's text places, at its place (`diagram.placed`).
    places: tuple[diagram_lib.Placed, ...] = ()
    # Of a lowering that drew, what it chose, in the diagram's names.
    choices: choices_pb2.DiagramChoices | None = None

    @property
    def drawn(self) -> bool:
        """Whether it was lowered, so that its cell holds its routing."""
        return self.stage not in ("placement", "expansion", "lowering")

    def failed(
        self, stage: str, failure: str, error: BaseException | None = None
    ) -> Outcome:
        self.stage = stage
        self.failure = failure
        self.error = error
        return self


def schematic(block: str) -> Generator[Message]:
    """`block`'s schematic generator, which each of its variants is drawn
    of, the one that `SCHEMATICS` names."""
    module, _, attribute = f"blocks.{SCHEMATICS[block]}".partition(":")
    found = getattr(importlib.import_module(module), attribute)
    assert isinstance(found, Generator)
    return found


# The package of each variant that another package than its block's
# declares, by its name, as the BUILD file's `_STICK_VARIANT_PACKAGES`
# gives it.
PACKAGES = {"inverter_x3": "buffer", "ota_low_offset": "ota"}


def package(variant: Variant) -> str:
    """The package, of blocks, that declares `variant`: its block's, or the
    one that `PACKAGES` gives."""
    return PACKAGES.get(variant.name, variant.block)


def parameters(variant: Variant) -> Message:
    """`variant`'s parameters, from its parameters library, as the layout
    action reads them."""
    return importlib.import_module(
        f"blocks.{package(variant)}.{variant.name}_parameters"
    ).parameters(variant.pdk)


# A source location in an error's text, `layout.py:1234`, whose line an
# edit above it moves.
_SOURCE_LINE = re.compile(r"(\b[\w.-]+\.py):\d+\b")


def _text(error: Exception) -> str:
    """`error`'s type and text, its Python source lines without their
    numbers, as a golden pins an error (block_golden.py, `failed`)."""
    return _SOURCE_LINE.sub(r"\1", f"{type(error).__name__}: {error}")


def _expand(
    variant: Variant,
    diagram: Diagram,
    programs: Programs,
    rows: Path,
    work: Path,
    free: str | None = None,
) -> subprocess.CompletedProcess[str]:
    """`stick_expand` on `variant`'s placed rows at `rows`, writing into `work`
    the `Expanded` and, as text, `expanded.txt`; with `--free=` where `free`
    names tracks to free, the search's own mode, which the harness never
    asks for (decisions/routing.md, "The expansion's freeing is the
    search's own mode, ...")."""
    files = ":".join(
        [
            variant.name,
            variant.pdk,
            variant.parameters,
            variant.circuit,
            variant.images,
            variant.descriptor,
        ]
    )
    return subprocess.run(
        [
            programs.stick_expand,
            f"--diagram={diagram.path}",
            f"--descriptors={diagram.descriptors}",
            f"--message={diagram.message}",
            f"--pdks={diagram.pdks}",
            f"--pdk-descriptors={programs.pdk_descriptors}",
            f"--variant={files}",
            f"--rows={rows}",
            f"--output={work / 'expanded.binpb'}",
            f"--text={work / 'expanded.txt'}",
            *([] if free is None else [f"--free={free}"]),
        ],
        capture_output=True,
        text=True,
        check=False,
    )


def draw(
    variant: Variant,
    diagram: Diagram,
    programs: Programs,
    *,
    lower: bool = True,
    free: str | None = None,
    limits: Limits | None = None,
    deadline: float | None = None,
) -> Outcome:
    """`variant` drawn from `diagram` through `finish`, or as far as it
    draws; only through the expansion where not `lower`. Its expansion as
    text (`Outcome.expansion`) is the `Expanded` as text, or its
    diagnostics, or else the stage before it that failed and what it failed
    with. The rows are placed by the build's rows step
    (`diagram_drawer.placed_rows`), and the lowering and `finish` are the
    drawing program's (`programs.draw`, `program_drawn`). `free`,
    `stick_expand`'s `--free`, and `limits`, the lowering's solves', a
    build's where None, are the search's alone (stick_draw_report.py): the
    harness's own draws never give them. `deadline`, in seconds of
    wall-clock time, a tool's (`run_drawing`), stops the program there, a
    failure at `lowering`: the harness's own tests give none, which Bazel's
    timeouts bound."""
    outcome = Outcome(variant)
    params = parameters(variant)
    pdk = pdk_lib.load(variant.pdk)
    drawn_from = diagram_lib.Diagram(
        Path(diagram.path),
        Path(diagram.descriptors),
        tuple(diagram.pdks.split(",")),
        f"//blocks/{package(variant)}:{variant.name}",
    )
    files = diagram_lib.Variant(
        variant.name,
        variant.pdk,
        diagram.message,
        Path(variant.parameters),
        Path(variant.circuit),
        Path(variant.images),
        Path(variant.descriptor),
    )
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        rows = work / "rows.binpb"
        start = time.perf_counter()
        cpu = _cpu()
        try:
            placed = diagram_drawer.placed_rows(
                drawn_from,
                files,
                Path(variant.declarations),
                Path(variant.statements),
                rows,
                None,
            )
        except ValueError as error:
            outcome.failed("placement", _text(error), error)
            outcome.expansion = f"placement: {outcome.failure}\n"
            return outcome
        finally:
            outcome.times["placement"] = time.perf_counter() - start
            outcome.cpu["placement"] = _cpu() - cpu

        start = time.perf_counter()
        cpu = _cpu()
        ran = _expand(variant, diagram, programs, rows, work, free)
        if ran.returncode not in (0, 1):
            raise RuntimeError(f"stick_expand on {variant.label}: {ran.stderr}")
        outcome.times["expansion"] = time.perf_counter() - start
        outcome.cpu["expansion"] = _cpu() - cpu
        if ran.returncode == 1:
            outcome.expansion = ran.stdout
            return outcome.failed("expansion", ran.stdout)
        expanded = expansion_pb2.Expanded.FromString(
            (work / "expanded.binpb").read_bytes()
        )
        outcome.expansion = (work / "expanded.txt").read_text()
        outcome.expanded = expanded
        outcome.graph = graph_of_message(expanded.graph)
        outcome.pins = {
            pin.name: Shape(pin.shape.layer, Rect.of(pin.shape.rect), pin.shape.net)
            for pin in placed.rows.pins
        }
        if not lower:
            return outcome
        block = schematic(variant.block)(params, pdk)
        tech = diagram_drawer.drawn_tech(pdk, Path(variant.statements))
        start = time.perf_counter()
        cpu = _cpu()
        try:
            return program_drawn(
                outcome,
                diagram,
                programs,
                block,
                tech,
                placed,
                params,
                work,
                limits,
                deadline,
            )
        finally:
            outcome.times["lowering"] = time.perf_counter() - start
            outcome.cpu["lowering"] = _cpu() - cpu


def program_drawn(
    outcome: Outcome,
    diagram: Diagram,
    programs: Programs,
    block: Block,
    tech: Tech,
    placed: placement_pb2.Placed,
    parameters: Message,
    work: Path,
    limits: Limits | None,
    deadline: float | None = None,
) -> Outcome:
    """`outcome` with what the drawing program drew of its variant, whose
    schematic `block`, rules `tech` and placed rows `placed` stand at
    `parameters`, and whose expansion's `Expanded` and rows are `work`'s, on
    the build's line of the block's own drawing, as a drawer in a tool's
    process runs it (diagram_drawer.py's `drawn_by_program`), at `limits`, a build's
    where None, stopped at `deadline` where given: its drawing read back from
    what the program wrote (`read_drawn`); or its refusal at the stage that
    its record names (`refused_stage`), of `finish` with what its lowering
    drew and chose, and of its choices with what it drew
    (`drawn_before_refusal`); or, stopped, a failure at `lowering`."""
    variant = outcome.variant
    assert programs.draw is not None, "the harness lowers by the drawing program"
    program = Path(programs.draw)
    drawn_from = diagram_lib.Diagram(
        Path(diagram.path),
        Path(diagram.descriptors),
        tuple(diagram.pdks.split(",")),
        f"//blocks/{package(variant)}:{variant.name}",
    )
    files = diagram_lib.Variant(
        variant.name,
        variant.pdk,
        diagram.message,
        Path(variant.parameters),
        Path(variant.circuit),
        Path(variant.images),
        Path(variant.descriptor),
    )
    parts, level_one, written = work / "parts", work / "level_1_cells", work / "drawn"
    for made in (parts, level_one, written):
        made.mkdir()
    text = diagram_drawer.parameters_text(files, parameters, work / "parameters.txtpb")
    line = [
        "draw",
        *diagram_drawer.drawing_variant(
            drawn_from,
            files,
            text,
            diagram_lib.Programs(Path(), Path(), Path(programs.pdk_descriptors)),
        ),
        f"--diagram={drawn_from.path}",
        f"--declarations={variant.declarations}",
        f"--statements={variant.statements}",
        f"--subcells={parts}",
        f"--subcell-cells={level_one}",
        f"--rows={work / 'rows.binpb'}",
        f"--expanded={work / 'expanded.binpb'}",
        *diagram_drawer.block_outputs(written),
        *diagram_drawer.limit_words(limits),
    ]
    try:
        diagram_drawer.run_drawing(program, line, deadline)
    except diagram_drawer.DrawingStopped as stopped:
        return outcome.failed(
            "lowering", f"over {stopped.deadline:g} s of wall-clock time", stopped
        )
    except diagram_drawer.DrawingRefused as refused:
        outcome.limits = refused.limits
        stage = refused_stage(refused)
        # Refused once its lowering drew, which the Python's harness held
        # by then, as the program wrote it for the record.
        if refused.stage in (DrawFailure.FINISH, DrawFailure.CHOICES):
            outcome.lowered, outcome.choices = diagram_lib.drawn_before_refusal(written)
        if refused.lowering is None:
            # In the Python's class's name, as its harness wrote the error.
            said = f"{refused.refusal_class or 'LayoutError'}: {refused}"
            return outcome.failed(stage, _SOURCE_LINE.sub(r"\1", said), refused)
        assert outcome.expanded is not None
        outcome.places = diagram_lib.placed(
            refused.lowering, drawn_from, outcome.expanded
        )
        said = f"{type(refused.lowering).__name__}: {refused}"
        return outcome.failed(stage, _SOURCE_LINE.sub(r"\1", said), refused.lowering)
    found = diagram_drawer.read_drawn(
        written,
        block,
        tech,
        work / "rows.binpb",
        placed,
        work / "expanded.binpb",
    )
    outcome.layout = found
    outcome.lowered = found.lowered
    outcome.choices = found.choices[-1]
    outcome.limits = limits or BUILD_LIMITS
    return outcome


# The harness's stage of each step of the drawing program's at which it
# refuses a layout, as its record names it (draw_failure.proto's `Stage`):
# its lowering, `apply`, the expansion's sayings and its choices at
# `lowering`, which the Python's harness lowered at, and `finish` at its own.
_STAGES = {
    DrawFailure.LOWERING: "lowering",
    DrawFailure.APPLY: "lowering",
    DrawFailure.SAID: "lowering",
    DrawFailure.CHOICES: "lowering",
    DrawFailure.FINISH: "finish",
}


def refused_stage(refused: diagram_drawer.DrawingRefused) -> str:
    """The stage at which the drawing program refused a layout, as
    `refused`, its record of the refusal, names its step (`_STAGES`); a
    RuntimeError, a fault of Ledare's, of another step, its inputs read,
    its rows placed, its files written or what it drew, which no stage of
    the Python's harness reached through the program, or of none."""
    found = _STAGES.get(refused.stage)
    if found is None:
        named = (
            DrawFailure.Stage.Name(refused.stage)
            if refused.stage in DrawFailure.Stage.values()
            else str(refused.stage)
        )
        raise RuntimeError(
            f"the drawing program refused the layout at {named}, which is no "
            f"stage of the harness's: {refused}"
        )
    return found


def check(outcome: Outcome, directory: Path, magic: Path, netgen: Path) -> Outcome:
    """`outcome`'s finished cell checked by DRC and then LVS in
    `directory`, as `current_mirror_check_test` checks a cell: DRC's
    violations by rule, with their counts, or LVS's mismatches, as netgen's
    report gives them (`mismatches`)."""
    layout = outcome.layout
    assert outcome.stage is None and layout is not None
    pdk = pdk_lib.load(outcome.variant.pdk)
    directory.mkdir(parents=True, exist_ok=True)
    drawing = directory / "layout.gds"
    spice = directory / "schematic.spice"
    gds.write(layout.cell, layout.tech, drawing)
    # As the block's own LVS states them (verified.py): its dummies, and its
    # MIM capacitors that the cell turns a quarter, width and length swapped.
    spice.write_text(
        dummies.netlist(
            layout.schematic.package,
            dummies.by_module(layout.cell),
            pdk.descriptor,
            turned.by_module(layout.cell.library(outcome.variant.pdk)),
        )
    )
    start = time.perf_counter()
    cpu = _cpu()
    drc = drc_check.drc_report(pdk, drawing, directory / "drc")
    outcome.times["drc"] = time.perf_counter() - start
    outcome.cpu["drc"] = _cpu() - cpu
    if drc.violations:
        rules = sorted((r.name, r.violations) for r in drc.rules)
        return outcome.failed("drc", "".join(f"{n}: {count}\n" for n, count in rules))
    start = time.perf_counter()
    cpu = _cpu()
    lvs = lvs_check.lvs_report(magic, netgen, pdk, drawing, spice, directory / "lvs")
    outcome.times["lvs"] = time.perf_counter() - start
    outcome.cpu["lvs"] = _cpu() - cpu
    if not (lvs.netlists_match and lvs.properties_match):
        report = (directory / "lvs" / "lvs.report").read_text()
        return outcome.failed("lvs", mismatches(lvs.result, report))
    return outcome


# The lines of netgen's report that mark a mismatch of the netlists.
_MISMATCHES = ("**Mismatch**", "(no matching", "disconnected node")


def mismatches(result: str, report: str) -> str:
    """What netgen's `report` says differs, after its final `result`, each
    line's runs of spaces one space, in the report's order: each line of
    its subcircuits' summaries that it marks `**Mismatch**`, each net or
    device that it finds no match for, `(no matching net)` or `(no
    matching instance)`, and each node that it finds disconnected; and of
    netlists that match with property errors, each block that says so,
    from that line to the blank line after it, which names the devices
    compared, each property and its two values, and their networks, and
    the cells that it lists as having property errors."""
    said = [f"Final result: {result}\n"]
    block = False
    listed = False
    for line in report.splitlines():
        words = re.sub(r"\s+", " ", line.strip())
        if "with property errors" in line:
            block = True
        elif block and not words:
            block = False
        elif "The following cells had property errors" in line:
            listed = True
        elif listed and not words:
            listed = False
        if block or listed or any(mark in line for mark in _MISMATCHES):
            said.append(words + "\n")
    return "".join(said)


def stage_times(outcomes: Sequence[Outcome]) -> str:
    """Each outcome's times by stage, a line each, for a test's log."""
    lines = []
    for outcome in outcomes:
        times = ", ".join(f"{k} {v:.1f} s" for k, v in outcome.times.items())
        lines.append(f"{outcome.variant.label}: {times}\n")
    return "".join(lines)
