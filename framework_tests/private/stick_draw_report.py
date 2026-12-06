# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Draws one declared variant of a block from a stick diagram, as the
harness draws it (stick_layouts.py, `draw`), and writes its draw report
(ledare/layout/stick/search/draw_report.proto): how far it drew and what failed, the cell's
size, the lowering's objective's levels at what it drew, what its discovery
opened and the CP-SAT work of its passes, as the lowering reports them
(the drawing program's `--drawn`, its `objective` and `work`), where each
track and column stands,
in the diagram's names, and what the lowering chose, as the build's
drawing writes it (`name_<pdk>_choices.txtpb`, `DrawReport.choices`). The search for a better track order runs it on each
candidate in each variant (proposals/done/stick_blocks.md, step 6b).

The diagram is any file: an edited copy outside the source tree too. Its
rows' declarations and the statements that they draw by are made from it
by the build's declarations step (`stick_declarations` given the subcells'
directories), and it is drawn from its own layout's derived source, as the
build draws it, so that what the report says of a copy with a note or of
noncanonical text is the build's, at `layout`'s lines. A diagram whose
layout calls subcells is refused there, as the report draws none. The cell
is finished; with `--check`, DRC and LVS check it too.
The limits are the build's, but where `--limits` or `--workers` gives the
lowering's, which the drawing program is given as its own flags (both
opt-in overrides on this standalone tool; `stick_search` passes them to
freed draws alone, and builds pass neither).

    bazel run //framework_tests/private:stick_draw_report -- --block=strongarm \\
        --variant=strongarm --pdk=gf180mcuD --diagram=PATH [--check] \\
        [--output=report.txtpb] [--free=TRACK,...|*] \\
        [--limits=WORK,CONFLICTS,BUDGET] [--workers=N]

`--check` takes `--magic` and `--netgen`, their rlocation paths, which the
BUILD file's `args` give under `bazel run`.

`--variant` is the block's own name where left out, and `--output` stdout;
an output named `*.binpb` is written in binary, as the search reads it. The
output is written through a new file that replaces its name, never through
a link there (`write_replacing`), as the search's work files are written.
`--free` is the search's own mode (stick_expand's `--free`), which the
report records. `--limits` is the search's too: the deterministic time, in
CP-SAT's units, and the conflicts that one solve of the lowering may take,
and the deterministic time that a metric's solves may take in all, each
positive, the conflicts whole, which the drawing program is given as its
flags and passes on to the lowering's (draw_arguments.rs, lower.rs;
decisions/routing.md, "Budget the metric solve's work in CP-SAT's
deterministic time and its conflicts, ..."), and which a failure's message
names where it met one. The report records the limits
that the lowering solved at (`DrawReport.limits`), a build's or these, of
what it drew or of its failure, so that a report at a tool's limits is never
taken for a build's.
Under `bazel run`, relative paths are of the directory that it runs from.
It exits 0 where it wrote a report, whatever the report says, 2 where its
arguments don't read."""

from __future__ import annotations

import argparse
import hashlib
import math
import os
import re
import sys
import tempfile
from collections.abc import Callable, Mapping, Sequence
from dataclasses import replace
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from framework_tests.private import stick_layouts
from ledare.layout.drawers import diagram_drawer
from ledare.layout.routing.lowering import lowering_pb2
from ledare.layout.routing.lowering.messages import failure_of
from ledare.layout.routing.lowering.metric import ConstraintError, WorkLimit
from ledare.layout.routing.lowering.results import (
    Candidates,
    Discovery,
    Limits,
    Objective,
    Work,
)
from ledare.layout.stick import diagram as diagram_lib
from ledare.layout.stick.expansion import expansion_pb2
from ledare.layout.stick.search import draw_report_pb2 as pb
from ledare.runfiles import own_path

# Each diagram's block's PDKs, which its schema types `pdk()` by, as the
# BUILD file's `_STICK_DIAGRAMS` gives them.
PDKS = {
    "buck_stage": ("gf180mcuD", "sky130A"),
    "current_dac": ("gf180mcuD", "sky130A"),
    "current_mirror": ("gf180mcuD", "sky130A"),
    "double_tail": ("gf180mcuD", "sky130A"),
    "folded_cascode": ("gf180mcuD",),
    "inverter": ("gf180mcuD", "sky130A"),
    "miller_ota": ("gf180mcuD", "sky130A"),
    "mirror_bank": ("gf180mcuD", "sky130A"),
    "ota": ("gf180mcuD", "sky130A"),
    "ota_low_offset": ("gf180mcuD", "sky130A"),
    "power_switch": ("gf180mcuD", "sky130A"),
    "preamp": ("gf180mcuD",),
    "rc_lowpass": ("gf180mcuD", "sky130A"),
    "resistor_preamp": ("sky130A",),
    "strongarm": ("gf180mcuD", "sky130A"),
    "voltage_divider": ("gf180mcuD", "sky130A"),
}

# Each diagram's block's declared variants, as the BUILD file's
# `_STICK_VARIANTS` gives them, by their targets' names.
VARIANTS = {
    "buck_stage": ("buck_stage",),
    "current_dac": ("current_dac",),
    "current_mirror": (
        "current_mirror",
        "current_mirror_length0p9",
        "current_mirror_length1p1",
        "current_mirror_ratio1",
        "current_mirror_width3p6",
        "current_mirror_width4p4",
    ),
    "double_tail": ("double_tail",),
    "folded_cascode": ("folded_cascode",),
    "inverter": ("inverter", "inverter_x3"),
    "miller_ota": ("miller_ota",),
    "mirror_bank": ("mirror_bank",),
    "ota": ("ota", "ota_fast"),
    "ota_low_offset": ("ota_low_offset",),
    "power_switch": ("power_switch",),
    "preamp": ("preamp",),
    "rc_lowpass": ("rc_lowpass",),
    "resistor_preamp": ("resistor_preamp",),
    "strongarm": ("strongarm", "strongarm_four_tracks"),
    "voltage_divider": ("voltage_divider", "voltage_divider_units2_2"),
}

# The variants, on their PDKs, that a diagram isn't of, as the BUILD file's
# `_STICK_FAILURES` gives them: its `require` refuses them. None is, today.
UNDRAWN: set[tuple[str, str]] = set()

_STAGES = {
    "declarations": pb.DECLARATIONS,
    "placement": pb.PLACEMENT,
    "expansion": pb.EXPANSION,
    "lowering": pb.LOWERING,
    "finish": pb.FINISH,
    "drc": pb.DRC,
    "lvs": pb.LVS,
}

# A work limit's kind by the limit that it met (lowering.proto's
# `WorkLimit.limit`).
_LIMIT_KINDS = {
    "work": pb.WORK_LIMIT,
    "conflicts": pb.CONFLICT_LIMIT,
    "budget": pb.OUT_OF_BUDGET,
}

_REFUSED = {"REQUEST": pb.REFUSED, "GEOMETRY": pb.UNDETERMINED, "FAULT": pb.FAULT}

# The kind of the drawing program's refusal that isn't the lowering's own,
# by the class that the Python's drawing step raised it as, "" of
# LayoutError itself (draw_failure.proto's `refusal_class`), as
# `messages.failure_of` gave the Python's error: a LayoutError refused, a
# TechError invalid; any other class, a plain ValueError or a subclass of
# LayoutError's or of ValueError's, of none of the lowering's failures,
# unspecified.
_REFUSAL_CLASSES = {"": pb.REFUSED, "TechError": pb.INVALID}

# The deadline that the tool gives the drawing program, in seconds of
# wall-clock time, as no Bazel timeout bounds a tool that a designer runs
# (`stick_layouts.draw`'s `deadline`; decisions/routing.md, "Budget the
# metric solve's work ..."): far past any variant's drawing, as the longest
# check test, the folded cascode's, draws, checks and compares its variant
# in under 3 minutes, so that only a hang meets it, of the kind DEADLINE.
DEADLINE = 3600.0


def failure_kind(error: BaseException | None) -> pb.FailureKind:
    """The kind of the failure that a lowering raised, as the lowering's
    own message gives it (`messages.failure_of`): its case, a work limit by
    the limit that it met, a solve's work or conflict limit or the budget,
    and a refusal by its kind; a conflict to which its caller added the
    room (`lowered.lower`), which that message doesn't hold, a conflict;
    the drawing program's refusal of another step at `lowering`, by the
    class that the Python's step raised it as (`_REFUSAL_CLASSES`); the
    drawing stopped at the tool's deadline, DEADLINE; anything else,
    unspecified."""
    if isinstance(error, diagram_drawer.DrawingStopped):
        return pb.DEADLINE
    if isinstance(error, diagram_drawer.DrawingRefused) and error.lowering is None:
        return _REFUSAL_CLASSES.get(error.refusal_class, pb.FAILURE_KIND_UNSPECIFIED)
    if not isinstance(error, Exception):
        return pb.FAILURE_KIND_UNSPECIFIED
    try:
        failure = failure_of(error)
    except TypeError:
        if isinstance(error, ConstraintError):
            return pb.CONFLICT
        return pb.FAILURE_KIND_UNSPECIFIED
    case = failure.WhichOneof("failure")
    if case == "work_limit":
        return _LIMIT_KINDS[failure.work_limit.WhichOneof("limit") or "work"]
    if case == "refused":
        return _REFUSED.get(
            lowering_pb2.Refused.Kind.Name(failure.refused.kind), pb.FAULT
        )
    return {
        "conflict": pb.CONFLICT,
        "unanchored": pb.UNANCHORED,
        "box_dependent": pb.BOX_DEPENDENT,
        "unproven": pb.UNPROVEN,
        "invalid": pb.INVALID,
    }.get(case or "", pb.FAILURE_KIND_UNSPECIFIED)


def limit_met(error: BaseException | None) -> pb.LimitMet | None:
    """The limit that a lowering's failure met, at its value, and the pass
    and the solve that met it, as the lowering's record of it holds them
    (metric.py's `WorkLimit`, lowering.proto's); None of any other
    failure."""
    if not isinstance(error, WorkLimit):
        return None
    found = pb.LimitMet(lowering_pass=error.pass_, what=error.what)
    limit = error.limit
    if limit.met == "conflicts":
        found.conflicts = int(limit.value)
    elif limit.met == "work":
        found.work = limit.value
    else:
        found.budget = limit.value
    return found


def limits(given: str) -> Limits:
    """The limits that `--limits` gives, `WORK,CONFLICTS,BUDGET`: a work
    limit and a budget each a positive, finite number, and a conflict limit
    a whole number from 1 to 2^63 - 1, which the lowering's program takes;
    an `argparse.ArgumentTypeError` that says what isn't."""
    parts = given.split(",")
    if len(parts) != 3:
        raise argparse.ArgumentTypeError(
            f"{given!r} is not WORK,CONFLICTS,BUDGET, three numbers"
        )
    work, conflicts, budget = parts
    found: list[float] = []
    for name, value in (("work", work), ("budget", budget)):
        try:
            number = float(value)
        except ValueError:
            number = math.nan
        if not (number > 0 and math.isfinite(number)):
            raise argparse.ArgumentTypeError(
                f"its {name}, {value!r}, is not a positive, finite number"
            )
        found.append(number)
    if not (conflicts.isdecimal() and 0 < int(conflicts) < 2**63):
        raise argparse.ArgumentTypeError(
            f"its conflicts, {conflicts!r}, are not a whole number from 1 to "
            f"{2**63 - 1}"
        )
    return Limits(found[0], int(conflicts), found[1])


def workers(given: str) -> int:
    """The CP-SAT worker count that `--workers` gives: a whole number from
    1 to 2^31 - 1 (ASCII digits with optional leading `+`, matching
    `lower`'s Rust `i32` parser); an `argparse.ArgumentTypeError` that says
    what isn't."""
    if not (re.fullmatch(r"\+?[0-9]+", given) and 0 < int(given) < 2**31):
        raise argparse.ArgumentTypeError(
            f"{given!r} is not a whole number from 1 to {2**31 - 1}"
        )
    return int(given)


def solved_at(outcome: stick_layouts.Outcome) -> Limits | None:
    """The limits that `outcome`'s lowering solved at (`Outcome.limits`):
    of a refusal, those that the drawing program's record names; of a
    drawing, those that the program was given; None where nothing was
    lowered, as of a draw that stopped before it."""
    return outcome.limits


def frames(
    index: Sequence[expansion_pb2.FrameIndex],
    points: Mapping[str, tuple[int, int]],
) -> list[pb.FrameReport]:
    """Where each track and column of the expansion's index stands, by
    the points that the lowering placed its nodes at: each wire's height
    and its stops' x, each track's lowest and highest wire and its gap to
    the next track below that stands, and each column's x and height. A
    wire or column of which no node stands is left out, and a track
    without a wire that stands."""
    found = []
    for frame in index:
        report = pb.FrameReport(label=frame.label)
        for track in frame.tracks:
            wires = []
            for wire in track.wires:
                stops = [points[n] for n in wire.stops if n in points]
                if not stops:
                    continue
                xs = [x for x, _ in stops]
                wires.append(
                    pb.WireReport(
                        name=wire.name,
                        start=wire.start,
                        end=wire.end,
                        net=wire.net,
                        layer=wire.layer,
                        y=stops[0][1],
                        x_low=min(xs),
                        x_high=max(xs),
                    )
                )
            if not wires:
                continue
            ys = [w.y for w in wires]
            if report.tracks:
                above = report.tracks[-1]
                above.gap_below = above.y_low - max(ys)
            report.tracks.append(
                pb.TrackReport(
                    label=track.label, y_low=min(ys), y_high=max(ys), wires=wires
                )
            )
        for column in frame.columns:
            nodes = [points[n] for n in column.nodes if n in points]
            if not nodes:
                continue
            ys = [y for _, y in nodes]
            report.columns.append(
                pb.ColumnReport(
                    label=column.label,
                    net=column.net,
                    layer=column.layer,
                    x=nodes[0][0],
                    y_low=min(ys),
                    y_high=max(ys),
                )
            )
        found.append(report)
    return found


def objective(levels: Objective) -> pb.Objective:
    """The lowering's objective's ``levels`` at what it drew, as the draw
    report holds them, field for field, each set, but a side of the box
    that the lowering leaves None, where the request has no box, unset."""
    found = pb.Objective(
        connections_by_one_cut=levels.connections_by_one_cut,
        line_ends=levels.line_ends,
        wire_length=levels.wire_length,
        bounded_edges=levels.bounded_edges,
        choices_not_preferred=levels.choices_not_preferred,
        rows_between=levels.rows_between,
    )
    if levels.box_height is not None:
        found.box_height = levels.box_height
    if levels.box_width is not None:
        found.box_width = levels.box_width
    return found


def passes(discovery: Discovery, work: Work) -> list[pb.Pass]:
    """Each pass of the lowering's ``discovery`` that found anything, in
    order: the orders that it stated, as they have one relation, the open
    choices that it opened, and its CP-SAT work, that of the pass of its
    kind in the lowering's ``work`` (``Found.pass_``, ``PassWork.pass_``), unset
    where the work lists none of it."""
    found = []
    for one in discovery.passes:
        candidates = one.candidates or Candidates()
        passed = pb.Pass(stated=len(candidates.forced), choices=len(candidates.pairs))
        spent = [p.units for p in work.passes if p.pass_ == one.pass_]
        if spent:
            passed.cpsat = spent[0]
        found.append(passed)
    return found


def report(
    outcome: stick_layouts.Outcome, text: str, free: str | None = None
) -> pb.DrawReport:
    """The draw report of `outcome`, of the diagram whose text is `text`:
    what failed, in the build's words and, of a lowering's failure that
    names the graph's things, at the diagram's places (`Outcome.places`);
    DRC's and LVS's results where they ran, by the stages that it timed,
    the tracks that `free` freed, `stick_expand`'s `--free`, the limits
    that the lowering solved at (`solved_at`), and where the lowering drew,
    its objective's levels and its passes' CP-SAT work, in all and of each
    pass of its discovery (`objective`, `passes`), as `--drawn` holds them,
    and what it chose, in
    the diagram's names, as the build's drawing writes them
    (`Outcome.choices`)."""
    variant = outcome.variant
    found = pb.DrawReport(
        block=variant.block,
        variant=variant.name,
        pdk=variant.pdk,
        diagram_sha256=hashlib.sha256(text.encode()).hexdigest(),
    )
    _freed(found, free)
    limits = solved_at(outcome)
    if limits is not None:
        recorded = pb.Limits(
            work=limits.work, conflicts=limits.conflicts, budget=limits.budget
        )
        if limits.workers > 1:
            recorded.workers = limits.workers
        found.limits.CopyFrom(recorded)
    found.outcome.passed = outcome.stage is None
    if "drc" in outcome.times:
        found.outcome.drc = pb.FAILED if outcome.stage == "drc" else pb.PASSED
    if "lvs" in outcome.times:
        found.outcome.lvs = pb.FAILED if outcome.stage == "lvs" else pb.PASSED
    if outcome.stage is not None:
        found.outcome.stage = _STAGES[outcome.stage]
        found.outcome.message = outcome.failure
        found.outcome.places.extend(
            pb.Place(
                name=p.name,
                start=p.place.start,
                end=p.place.end,
                line=p.line,
                column=p.column,
                what=p.place.what,
            )
            for p in outcome.places
        )
        if outcome.stage == "lowering":
            found.outcome.kind = failure_kind(outcome.error)
            met = limit_met(outcome.error)
            if met is not None:
                found.outcome.limit_met.CopyFrom(met)
    for stage, seconds in outcome.cpu.items():
        found.work.cpu.add(stage=_STAGES[stage], seconds=seconds)
    drawn = outcome.lowered
    if drawn is None:
        return found
    found.objective.CopyFrom(objective(drawn.objective))
    found.work.constraints = drawn.constraints
    found.work.cpsat = drawn.work.units
    found.work.passes.extend(passes(drawn.discovery, drawn.work))
    # No cell of a layout that `finish` refused, which the program writes
    # none of.
    if outcome.layout is not None:
        box = outcome.layout.cell.bbox
        width, height = box.x1 - box.x0, box.y1 - box.y0
        found.cell.CopyFrom(pb.Cell(width=width, height=height, area=width * height))
    if outcome.expanded is not None:
        points = {name: (x, y) for name, x, y in drawn.points}
        found.frames.extend(frames(outcome.expanded.frames, points))
    if outcome.choices is not None:
        found.choices.append(outcome.choices)
    return found


def _freed(found: pb.DrawReport, free: str | None) -> None:
    """Records in `found` what `free` frees, `stick_expand`'s `--free`."""
    if free is None:
        return
    if free == "*":
        found.freed.all = True
    else:
        found.freed.tracks.extend(sorted(t for t in free.split(",") if t))


def text_of(found: pb.DrawReport) -> str:
    """The report as its file holds it, with the header that names its
    message."""
    return (
        "# proto-file: ledare/layout/stick/search/draw_report.proto\n"
        "# proto-message: ledare.stick.search.DrawReport\n"
        + text_format.MessageToString(found)
    )


def _declarations(
    diagram: stick_layouts.Diagram,
    files: Sequence[str],
    program: str,
    pdk_descriptors: str,
    work: Path,
) -> tuple[Path, Path, Path] | str:
    """The rows' declarations and the statements that they draw by of the
    variant whose files are `files`, and the block's own layout's derived
    source, as the build's declarations step writes them into `work`
    (diagram.py, `declarations`, given the subcells' directories): the
    derived source the diagram itself, byte for byte, where it is, else
    `layout`, as of a diagram with a note or a text that the formatter would
    change, whose lines aren't the file's, so that what the steps after say
    of it is what the build's say. Or the front end's diagnostics, where the
    diagram doesn't read or check there; or why the report can't draw a
    diagram whose layout calls subcells, which it draws none of."""
    declarations, statements = work / "declarations.binpb", work / "statements.binpb"
    name, pdk, parameters, circuit, images, descriptor = files
    given = diagram_lib.Subcells(work / "subcells", work / "parts", work / "source")
    try:
        diagram_lib.declarations(
            diagram_lib.Programs(Path(program), Path(), Path(pdk_descriptors)),
            diagram_lib.Diagram(
                Path(diagram.path),
                Path(diagram.descriptors),
                tuple(diagram.pdks.split(",")),
                diagram.block,
            ),
            diagram_lib.Variant(
                name,
                pdk,
                diagram.message,
                Path(parameters),
                Path(circuit),
                Path(images),
                Path(descriptor),
            ),
            declarations,
            statements,
            subcells=given,
        )
    except diagram_lib.DiagramError as error:
        return error.diagnostics
    level = given.parts / "level_1"
    called = sorted(p.name for p in level.iterdir()) if level.is_dir() else []
    if called:
        return (
            f"{Path(diagram.path).name}: its layout calls the subcells "
            f"{', '.join(called)}, which the draw report draws none of\n"
        )
    return declarations, statements, diagram_lib.derived_source(given.source)


def draw(
    block: str,
    name: str,
    pdk: str,
    path: Path,
    find: Callable[[str], str],
    *,
    tools: tuple[Path, Path] | None = None,
    free: str | None = None,
    limits: Limits | None = None,
    workers: int | None = None,
    deadline: float | None = DEADLINE,
) -> pb.DrawReport:
    """The draw report of `block`'s variant `name` on `pdk`, drawn from the
    diagram at `path`; `find` gives a file's path of its path in the main
    repository's runfiles, and DRC and LVS check the finished cell where
    `tools`, magic and netgen, are given. Where `free` is given, the
    tracks that it names, or all for `*`, are freed of their orders
    against each other (`stick_expand`'s `--free`), the search's own mode,
    which the report records. Where `limits` or `workers` (> 1) are given,
    the lowering's solves are held to them rather than to a build's; the
    report records those that it solved at, either. The drawing program is
    stopped at `deadline`, in seconds of wall-clock time, a failure at
    `lowering` of the kind DEADLINE.

    It draws from a copy of the diagram named as the block's own,
    `<block>.stk`, so that what the report says of it, as the diagnostics'
    places, is the same whatever the given file's name; and, as the build
    does, from that copy's derived source (`_declarations`), so that what it
    says of a copy with a note, or a text that the formatter would change,
    is what the build says, at the lines of `layout`."""
    if workers is not None:
        if limits is not None:
            limits = replace(limits, workers=workers)
        elif workers != 1:
            limits = replace(stick_layouts.BUILD_LIMITS, workers=workers)
    text = path.read_text()
    # The block's parameters message, by its full name, as its schema types
    # the diagram's formulas.
    variant = stick_layouts.Variant(block, name, pdk, "", "", "", "", "", "")
    descriptor = stick_layouts.parameters(variant).DESCRIPTOR
    assert descriptor is not None
    message = descriptor.full_name
    package = stick_layouts.package(variant)
    files = [
        find(f"blocks/{package}/{name}_{pdk}_parameters.binpb"),
        find(f"blocks/{package}/{name}_{pdk}_schematic_circuit.binpb"),
        find(f"blocks/{package}/{name}_{pdk}_net_images.binpb"),
        find(f"pdks/{pdk}/{pdk}.binpb"),
    ]
    pdk_descriptors = find("ledare/layout/stick/frontend/pdk_descriptors.binpb")
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        copy = work / f"{block}.stk"
        copy.write_text(text)
        diagram = stick_layouts.Diagram(
            block,
            str(copy),
            find(f"framework_tests/private/{block}_parameters_descriptors.binpb"),
            message,
            ",".join(PDKS[block]),
        )
        made = _declarations(
            diagram,
            [name, pdk, *files],
            find("ledare/layout/stick/expansion/stick_declarations"),
            pdk_descriptors,
            work,
        )
        if isinstance(made, str):
            found = pb.DrawReport(
                block=block,
                variant=name,
                pdk=pdk,
                diagram_sha256=hashlib.sha256(text.encode()).hexdigest(),
            )
            _freed(found, free)
            found.outcome.stage = pb.DECLARATIONS
            found.outcome.message = made
            return found
        variant = stick_layouts.Variant(
            block, name, pdk, str(made[0]), str(made[1]), *files
        )
        # The steps after read the derived source, as the build's do.
        diagram = replace(diagram, path=str(made[2]))
        programs = stick_layouts.Programs(
            find("ledare/layout/stick/expansion/stick_expand"),
            pdk_descriptors,
            find("ledare/layout/draw/draw"),
        )
        outcome = stick_layouts.draw(
            variant, diagram, programs, free=free, limits=limits, deadline=deadline
        )
        if tools is not None and outcome.stage is None:
            outcome = stick_layouts.check(outcome, work / "checks", *tools)
    return report(outcome, text, free)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--block", required=True, choices=sorted(PDKS))
    parser.add_argument("--variant")
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--diagram", required=True, type=Path)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--check", action="store_true")
    # The search's own mode: the tracks, by their labels, or `*`.
    parser.add_argument("--free")
    # The search's too: the lowering's limits, WORK,CONFLICTS,BUDGET, and
    # CP-SAT workers for branching solves.
    parser.add_argument("--limits", type=limits)
    parser.add_argument("--workers", type=workers)
    # Magic's and netgen's rlocation paths, which the BUILD file gives.
    parser.add_argument("--magic")
    parser.add_argument("--netgen")
    try:
        args = parser.parse_args(argv)
    except SystemExit as exit:
        return 2 if exit.code else 0
    if args.pdk not in PDKS[args.block]:
        print(f"{args.block} isn't drawn on {args.pdk}", file=sys.stderr)
        return 2
    here = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    diagram = args.diagram if args.diagram.is_absolute() else here / args.diagram
    files = runfiles.Create()
    assert files is not None

    def located(path: str) -> str:
        found = files.Rlocation(path)
        if found is None or not Path(found).exists():
            raise FileNotFoundError(f"{path} isn't in the runfiles")
        return found

    tools = None
    if args.check:
        if not (args.magic and args.netgen):
            print("--check takes --magic and --netgen", file=sys.stderr)
            return 2
        tools = (Path(located(args.magic)), Path(located(args.netgen)))
    found = draw(
        args.block,
        args.variant or args.block,
        args.pdk,
        diagram,
        lambda path: located(own_path(f"{path}")),
        tools=tools,
        free=args.free,
        limits=args.limits,
        workers=args.workers,
    )
    if args.output is None:
        sys.stdout.write(text_of(found))
        return 0
    output = args.output if args.output.is_absolute() else here / args.output
    if output.suffix == ".binpb":
        write_replacing(output, found.SerializeToString())
    else:
        write_replacing(output, text_of(found).encode())
    return 0


def write_replacing(path: Path, data: bytes) -> None:
    """`data` written as the file `path` through a new file beside it,
    `.<name>.<pid>`, that replaces the name (`os.replace`), so that a link
    under the name is replaced, never written through. The new file is
    created exclusively, which follows no link, a link under its name
    removed first, the link itself, and it is removed where anything fails
    before it replaces the name."""
    written = path.with_name(f".{path.name}.{os.getpid()}")
    try:
        file = written.open("xb")
    except FileExistsError:
        written.unlink()
        file = written.open("xb")
    try:
        with file:
            file.write(data)
        os.replace(written, path)
    except BaseException:
        written.unlink(missing_ok=True)
        raise


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
