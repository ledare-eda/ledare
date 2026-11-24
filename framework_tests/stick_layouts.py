"""The harness that draws the example stick diagrams (stick/*.stk)
end to end, in each declared variant of their blocks
(proposals/done/stick_blocks.md, "The harness"), until a block draws from its
diagram (step 3):

- the variant's `Layout`, of its schematic and parameters, as the drawing
  step makes it (ledare/layout/stick/diagram.py, `DiagramLayout.draw`),
  with the parameters' matched devices that keep their layers' least
  enclosures stated, but not their `single_cuts`, as the diagram states its
  own;
- the statements that the rows draw by, which `stick_declarations` writes
  beside the declarations for the variant, stated, and the rows placed from
  the diagram's declarations, the `.binpb` that it writes
  (`Layout.place_declarations`), at the stage `placement`;
- `stick_expand` on the placed rows (`NativeRows.placed.rows`), at the
  stage `expansion`;
- the graph read through graph_messages.py; the cell's abutting edges and
  its pins' places that the expansion gives, stated as `Layout.abut` and
  `Layout.pins_at`; its statements, read through statements_messages.py,
  stated on the layout as the drawing step states them; and the graph lowered
  once through routing/lowered.py's `apply_lowering`, with the rows' pins
  and objects (`objects_of`), as the drawing step lowers, and what the
  expansion says of the drawn cell set on it as the build's actions set it
  (ledare/layout/stick/diagram.py, `mark`), at the stage `lowering`,
  stopped where it takes more than `LOWERING_CPU` of CPU time, its failure
  located at the diagram's places as the drawing step locates it
  (`located`);
- the cell finished, at the stage `finish`;
- the cell's DRC and LVS (`check`), as `current_mirror_check_test` checks a
  cell that no block draws, at the stages `drc` and `lvs`.

A variant stops at the first stage that fails, which `Outcome` gives with
what it fails with there, as the failure list pins it
(stick_layouts_failures.py).
"""

from __future__ import annotations

import importlib
import os
import re
import signal
import subprocess
import tempfile
import time
from collections.abc import Callable, Iterator, Mapping, Sequence
from contextlib import contextmanager
from dataclasses import dataclass, field, replace
from pathlib import Path

from google.protobuf.message import Message

from ledare.layout import abutment, dummies, gds
from ledare.layout.cell import Edge, Shape
from ledare.layout.layout import (
    Layout,
    NativeRows,
    parameters_no_matched_enclosures,
)
from ledare.layout.routing import tool_limits
from ledare.layout.routing.graph import Graph
from ledare.layout.routing.graph_messages import graph_of_message
from ledare.layout.routing.lowered import DrawnGraph, apply_lowering, objects_of
from ledare.layout.routing.lowering.results import Limits
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.statements_messages import statement_of_message
from ledare.layout.statements_pb2 import Statements
from ledare.layout.stick import choices_pb2
from ledare.layout.stick import diagram as diagram_lib
from ledare.layout.stick.expansion import expansion_pb2
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Generator
from ledare.signoff.drc import drc_check
from ledare.signoff.lvs import lvs_check

# The stages at which a variant can fail, in order.
STAGES = ("placement", "expansion", "lowering", "finish", "drc", "lvs")

# The CPU time, in seconds, that one variant's lowering may take before the
# harness stops it, as `lowering: over 600 s of CPU time`, so that a
# lowering that doesn't finish fails its variant rather than its test. CPU
# time, not wall time, as load stretches the one and not the other. The
# slowest lowerings that finish, the folded cascode's 119 s and the buck
# stage's 105 s on sky130A, at a load of the twelve check tests at once
# (2026-11-15), so 600 s holds them five times over, where a wall-clock
# deadline would need four times their time under load to hold them
# (decisions/netlists_and_simulation.md, "A test's size is the least whose
# timeout ..."). With 2e's correspondences and without 2d's orders, the
# folded cascode's ran 30 minutes in the single-cut pass's discovery
# without finishing. It counts this process's CPU time alone, not that of
# the lowering's program, `lower`, a process of its own, whose solves its
# limits bound, a build's or a tool's (stick_draw_report's `--limits`).
LOWERING_CPU = 600


def _cpu() -> float:
    """The CPU time, in seconds, that this process and the processes that it
    waited for have taken: a stage's programs run as processes of their
    own, the lowering's `lower` among them, whose time is the stage's."""
    times = os.times()
    return times.user + times.system + times.children_user + times.children_system


class LoweringOverrun(BaseException):
    """A lowering stopped at its deadline (`LOWERING_CPU`): a
    BaseException, so that no handler of the lowering's own catches it."""


@contextmanager
def _cpu_deadline(seconds: int) -> Iterator[None]:
    """Raises LoweringOverrun in what runs within it once the process has
    spent `seconds` of CPU time there (`ITIMER_PROF`). It stops Python's
    code at once, and a native call, as CP-SAT's, where it returns, which
    its work limits bound."""

    def stop(signum: int, frame: object) -> None:
        raise LoweringOverrun

    previous = signal.signal(signal.SIGPROF, stop)
    signal.setitimer(signal.ITIMER_PROF, seconds)
    try:
        yield
    finally:
        signal.setitimer(signal.ITIMER_PROF, 0)
        signal.signal(signal.SIGPROF, previous)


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
    variant's files, by their paths."""

    stick_expand: str
    pdk_descriptors: str


@dataclass
class Outcome:
    """How far a variant drew: the stage that it failed at, None where it
    passed every stage drawn, and what it failed with there, as the
    failure list pins it, and the exception that it raised there, where it
    raised one (`error`); how long each stage took, in seconds, and how
    much CPU time (`cpu`), its programs' included; and what the stages made, for the goldens, the
    comparison and the draw report (stick_draw_report.py): its layout, from
    the placement on, its graph, the rows' pins and the `Expanded`, from the
    expansion on, the expansion as text (`expansion`), and what the
    lowering returned, from the lowering on (`lowered`). A lowering's
    failure that names the graph's things fails with its text located at
    the diagram's places, as the build's draw step locates it
    (`diagram.located`), with those places (`places`), and its `error` is
    the lowering's own, whose records its kind and its limit are read
    from. A lowering that drew gives what it chose, in the diagram's
    names, as the build's draw step writes them (`diagram.chosen`,
    `choices`)."""

    variant: Variant
    stage: str | None = None
    failure: str = ""
    error: BaseException | None = None
    times: dict[str, float] = field(default_factory=dict)
    cpu: dict[str, float] = field(default_factory=dict)
    layout: Layout | None = None
    graph: Graph | None = None
    pins: Mapping[str, Shape] = field(default_factory=dict)
    expansion: str = ""
    expanded: expansion_pb2.Expanded | None = None
    lowered: DrawnGraph | None = None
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
    numbers, as a golden pins an error (golden.py, `failed`)."""
    return _SOURCE_LINE.sub(r"\1", f"{type(error).__name__}: {error}")


def _edges(words: Sequence[str]) -> tuple[Edge, ...]:
    """The edges that `words` name, as `Layout.abut` takes them: a
    ValueError for a word that names none."""
    found: list[Edge] = []
    for word in words:
        edge = next((e for e in abutment.SIDES if e == word), None)
        if edge is None:
            raise ValueError(f"{word!r} is no edge of a cell")
        found.append(edge)
    return tuple(found)


def _expand(
    variant: Variant,
    diagram: Diagram,
    programs: Programs,
    native: NativeRows,
    work: Path,
    free: str | None = None,
) -> subprocess.CompletedProcess[str]:
    """`stick_expand` on `variant`'s rows `native`, writing into `work` the
    `Expanded` and, as text, `expanded.txt`; with `--free=` where `free`
    names tracks to free, the search's own mode, which the harness never
    asks for (decisions/routing.md, "The expansion's freeing is the
    search's own mode, ...")."""
    assert native.placed is not None
    rows = work / "rows.binpb"
    rows.write_bytes(native.placed.rows.SerializeToString())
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
) -> Outcome:
    """`variant` drawn from `diagram` through `finish`, or as far as it
    draws; only through the expansion where not `lower`. Its expansion as
    text (`Outcome.expansion`) is the `Expanded` as text, or its
    diagnostics, or else the stage before it that failed and what it failed
    with. `free`, `stick_expand`'s `--free`, and `limits`, the lowering's
    solves' (tool_limits.py's), a build's where None, are the search's
    alone (stick_draw_report.py): the harness's own draws never give
    them."""
    outcome = Outcome(variant)
    params = parameters(variant)
    pdk = pdk_lib.load(variant.pdk)
    start = time.perf_counter()
    cpu = _cpu()
    layout = Layout(schematic(variant.block)(params, pdk), pdk)
    layout.state(*parameters_no_matched_enclosures(params))
    outcome.layout = layout
    declarations = Declarations.FromString(Path(variant.declarations).read_bytes())
    drawn_by = Statements.FromString(Path(variant.statements).read_bytes())
    try:
        layout.state(*(statement_of_message(m) for m in drawn_by.statements))
        native = layout.place_declarations(declarations)
    except ValueError as error:
        outcome.failed("placement", _text(error), error)
        outcome.expansion = f"placement: {outcome.failure}\n"
        return outcome
    finally:
        outcome.times["placement"] = time.perf_counter() - start
        outcome.cpu["placement"] = _cpu() - cpu

    start = time.perf_counter()
    cpu = _cpu()
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        ran = _expand(variant, diagram, programs, native, work, free)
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
    graph = graph_of_message(expanded.graph)
    outcome.graph = graph
    outcome.pins = native.pins
    if not lower:
        return outcome

    # The file that the steps after read, the diagram's derived source, as
    # the build's draw step reads it, which places what the lowering names.
    drawn_from = diagram_lib.Diagram(
        Path(diagram.path),
        Path(diagram.descriptors),
        tuple(diagram.pdks.split(",")),
        diagram.block,
    )
    start = time.perf_counter()
    cpu = _cpu()
    try:
        with _cpu_deadline(LOWERING_CPU):
            if expanded.abut:
                layout.abut(*_edges(expanded.abut))
            if expanded.pins_at:
                layout.pins_at(expanded.pins_at)
            layout.state(*(statement_of_message(m) for m in expanded.statements))
            if limits is None:
                outcome.lowered = apply_lowering(
                    layout, graph, native.pins, objects_of(native)
                )
            else:
                outcome.lowered = tool_limits.apply_lowering(
                    layout, graph, native.pins, objects_of(native), limits=limits
                )
            diagram_lib.mark(layout, expanded)
        outcome.choices = diagram_lib.chosen(layout, expanded, drawn_from)
    except LoweringOverrun as error:
        return outcome.failed("lowering", f"over {LOWERING_CPU} s of CPU time", error)
    except ValueError as error:
        # Located as the build's draw step locates it, so that what fails
        # says what the build says.
        said = diagram_lib.located(error, drawn_from, expanded, declarations)
        outcome.places = diagram_lib.placed(error, drawn_from, expanded)
        return outcome.failed("lowering", _text(said), error)
    finally:
        outcome.times["lowering"] = time.perf_counter() - start
        outcome.cpu["lowering"] = _cpu() - cpu

    start = time.perf_counter()
    cpu = _cpu()
    try:
        layout.finish()
    except ValueError as error:
        return outcome.failed("finish", _text(error), error)
    finally:
        outcome.times["finish"] = time.perf_counter() - start
        outcome.cpu["finish"] = _cpu() - cpu
    return outcome


def check(outcome: Outcome, directory: Path, magic: Path, netgen: Path) -> Outcome:
    """`outcome`'s finished cell checked by DRC and then LVS in
    `directory`, as `current_mirror_check_test` checks a cell: DRC's
    violations by rule, with their counts, or LVS's mismatches, as netgen's
    report gives them (`mismatches`)."""
    layout = outcome.layout
    assert outcome.stage is None and layout is not None
    pdk = layout.pdk
    directory.mkdir(parents=True, exist_ok=True)
    drawing = directory / "layout.gds"
    spice = directory / "schematic.spice"
    gds.write(layout.cell, Tech(pdk), drawing)
    spice.write_text(
        dummies.netlist(
            layout.schematic.package, dummies.by_module(layout.cell), pdk.descriptor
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
