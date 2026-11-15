"""Draws one declared variant of a block from a stick diagram, as the
harness draws it (stick_layouts.py, `draw`), and writes its draw report
(ic/ledare/layout/stick/search/draw_report.proto): how far it drew and what failed, the cell's
size, what the lowering's discovery opened, and where each track and column
stands, in the diagram's names. The search for a better track order runs it
on each candidate in each variant (proposals/stick_blocks.md, step 6b).

The diagram is any file: an edited copy outside the source tree too. Its
rows' declarations and the statements that they draw by are made from it
(`stick_declarations`), as the harness's genrules make the checked-in
diagrams'. The cell is finished; with `--check`, DRC and LVS check it too.
The limits are the build's: the lowering's own, and the harness's CPU
deadline (`LOWERING_CPU`).

    bazel run //ic/framework_tests:stick_draw_report -- --block=strongarm \\
        --variant=strongarm --pdk=gf180mcuD --diagram=PATH [--check] \\
        [--output=report.txtpb] [--free=TRACK,...|*]

`--check` takes `--magic` and `--netgen`, their rlocation paths, which the
BUILD file's `args` give under `bazel run`.

`--variant` is the block's own name where left out, and `--output` stdout;
an output named `*.binpb` is written in binary, as the search reads it.
`--free` is the search's own mode (stick_expand's `--free`), which the
report records.
Under `bazel run`, relative paths are of the directory that it runs from.
It exits 0 where it wrote a report, whatever the report says, 2 where its
arguments don't read."""

from __future__ import annotations

import argparse
import hashlib
import os
import subprocess
import sys
import tempfile
from collections.abc import Callable, Mapping, Sequence
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.framework_tests import stick_layouts
from ic.ledare.layout.routing.lowering import lowering_pb2
from ic.ledare.layout.routing.lowering.messages import failure_of
from ic.ledare.layout.routing.lowering.metric import ConstraintError
from ic.ledare.layout.stick.expansion import expansion_pb2
from ic.ledare.layout.stick.search import draw_report_pb2 as pb

# Each diagram's block's PDKs, which its schema types `pdk()` by, as the
# BUILD file's `_STICK_DIAGRAMS` gives them.
PDKS = {
    "buck_stage": ("gf180mcuD", "sky130A"),
    "current_dac": ("gf180mcuD", "sky130A"),
    "folded_cascode": ("gf180mcuD",),
    "miller_ota": ("gf180mcuD", "sky130A"),
    "mirror_bank": ("gf180mcuD", "sky130A"),
    "strongarm": ("gf180mcuD", "sky130A"),
    "voltage_divider": ("gf180mcuD", "sky130A"),
}

# Each diagram's block's declared variants, as the BUILD file's
# `_STICK_VARIANTS` gives them, by their targets' names.
VARIANTS = {
    "buck_stage": ("buck_stage",),
    "current_dac": ("current_dac",),
    "folded_cascode": ("folded_cascode",),
    "miller_ota": ("miller_ota",),
    "mirror_bank": ("mirror_bank",),
    "strongarm": ("strongarm", "strongarm_four_tracks"),
    "voltage_divider": (
        "voltage_divider",
        "voltage_divider_authored",
        "voltage_divider_units2_2",
        "voltage_divider_units2_2_authored",
    ),
}

# The variants, on their PDKs, that a diagram isn't of, as the BUILD file's
# `_STICK_FAILURES` gives them: its `require` refuses them.
UNDRAWN = {("miller_ota", "sky130A")}

_STAGES = {
    "declarations": pb.DECLARATIONS,
    "placement": pb.PLACEMENT,
    "expansion": pb.EXPANSION,
    "lowering": pb.LOWERING,
    "finish": pb.FINISH,
    "drc": pb.DRC,
    "lvs": pb.LVS,
}

_REFUSED = {"REQUEST": pb.REFUSED, "GEOMETRY": pb.UNDETERMINED, "FAULT": pb.FAULT}


def failure_kind(error: BaseException | None) -> pb.FailureKind:
    """The kind of the failure that a lowering raised, as the lowering's
    own message gives it (`messages.failure_of`): its case, a work limit by
    whether it is the budget's and a refusal by its kind; a conflict to
    which its caller added the room (`lowered.lower`), which that message
    doesn't hold, a conflict; the harness's deadline, DEADLINE; anything
    else, unspecified."""
    if isinstance(error, stick_layouts.LoweringOverrun):
        return pb.DEADLINE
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
        return pb.OUT_OF_BUDGET if failure.work_limit.out_of_budget else pb.WORK_LIMIT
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


def report(
    outcome: stick_layouts.Outcome, text: str, free: str | None = None
) -> pb.DrawReport:
    """The draw report of `outcome`, of the diagram whose text is `text`:
    DRC's and LVS's results where they ran, by the stages that it timed,
    and the tracks that `free` freed, `stick_expand`'s `--free`."""
    variant = outcome.variant
    found = pb.DrawReport(
        block=variant.block,
        variant=variant.name,
        pdk=variant.pdk,
        diagram_sha256=hashlib.sha256(text.encode()).hexdigest(),
    )
    _freed(found, free)
    found.outcome.passed = outcome.stage is None
    if "drc" in outcome.times:
        found.outcome.drc = pb.FAILED if outcome.stage == "drc" else pb.PASSED
    if "lvs" in outcome.times:
        found.outcome.lvs = pb.FAILED if outcome.stage == "lvs" else pb.PASSED
    if outcome.stage is not None:
        found.outcome.stage = _STAGES[outcome.stage]
        found.outcome.message = outcome.failure
        if outcome.stage == "lowering":
            found.outcome.kind = failure_kind(outcome.error)
    for stage, seconds in outcome.cpu.items():
        found.work.cpu.add(stage=_STAGES[stage], seconds=seconds)
    drawn = outcome.lowered
    if drawn is None:
        return found
    found.objective.SetInParent()
    found.work.constraints = drawn.constraints
    for one in drawn.discovery.passes:
        forced, pairs = one.candidates or ((), ())
        found.work.passes.add(stated=len(forced), choices=len(pairs))
    assert outcome.layout is not None
    box = outcome.layout.cell.bbox
    width, height = box.x1 - box.x0, box.y1 - box.y0
    found.cell.CopyFrom(pb.Cell(width=width, height=height, area=width * height))
    if outcome.expanded is not None:
        points = {name: (x, y) for name, x, y in drawn.points}
        found.frames.extend(frames(outcome.expanded.frames, points))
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
        "# proto-file: ic/ledare/layout/stick/search/draw_report.proto\n"
        "# proto-message: ledare.stick.search.DrawReport\n"
        + text_format.MessageToString(found)
    )


def _declarations(
    diagram: stick_layouts.Diagram,
    files: Sequence[str],
    program: str,
    pdk_descriptors: str,
    work: Path,
) -> tuple[Path, Path] | str:
    """The rows' declarations and the statements that they draw by of the
    variant whose files are `files`, as `stick_declarations` writes them
    into `work`; or its diagnostics, where the diagram doesn't read or
    check there."""
    declarations, statements = work / "declarations.binpb", work / "statements.binpb"
    ran = subprocess.run(
        [
            program,
            f"--diagram={diagram.path}",
            f"--descriptors={diagram.descriptors}",
            f"--message={diagram.message}",
            f"--pdks={diagram.pdks}",
            f"--pdk-descriptors={pdk_descriptors}",
            f"--variant={':'.join(files)}",
            f"--output={declarations}",
            f"--statements={statements}",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if ran.returncode == 1:
        return ran.stdout
    if ran.returncode != 0:
        raise RuntimeError(f"stick_declarations: {ran.stdout}{ran.stderr}")
    return declarations, statements


def draw(
    block: str,
    name: str,
    pdk: str,
    path: Path,
    find: Callable[[str], str],
    *,
    tools: tuple[Path, Path] | None = None,
    free: str | None = None,
) -> pb.DrawReport:
    """The draw report of `block`'s variant `name` on `pdk`, drawn from the
    diagram at `path`; `find` gives a file's path of its path in the main
    repository's runfiles, and DRC and LVS check the finished cell where
    `tools`, magic and netgen, are given. Where `free` is given, the
    tracks that it names, or all for `*`, are freed of their orders
    against each other (`stick_expand`'s `--free`), the search's own mode,
    which the report records.

    It draws from a copy of the diagram named as the block's own,
    `<block>.stk`, so that what the report says of it, as the diagnostics'
    places, is the same whatever the given file's name."""
    text = path.read_text()
    # The block's parameters message, by its full name, as its schema types
    # the diagram's formulas.
    descriptor = stick_layouts.parameters(
        stick_layouts.Variant(block, name, pdk, "", "", "", "", "", "")
    ).DESCRIPTOR
    assert descriptor is not None
    message = descriptor.full_name
    files = [
        find(f"ic/blocks/{block}/{name}_{pdk}_parameters.binpb"),
        find(f"ic/blocks/{block}/{name}_{pdk}_schematic_circuit.binpb"),
        find(f"ic/blocks/{block}/{name}_{pdk}_net_images.binpb"),
        find(f"ic/ledare/pdk/{pdk}.binpb"),
    ]
    pdk_descriptors = find("ic/ledare/layout/stick/frontend/pdk_descriptors.binpb")
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        copy = work / f"{block}.stk"
        copy.write_text(text)
        diagram = stick_layouts.Diagram(
            block,
            str(copy),
            find(f"ic/framework_tests/{block}_parameters_descriptors.binpb"),
            message,
            ",".join(PDKS[block]),
        )
        made = _declarations(
            diagram,
            [name, pdk, *files],
            find("ic/ledare/layout/stick/expansion/stick_declarations"),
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
        programs = stick_layouts.Programs(
            find("ic/ledare/layout/stick/expansion/stick_expand"), pdk_descriptors
        )
        outcome = stick_layouts.draw(variant, diagram, programs, free=free)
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
        lambda path: located(f"_main/{path}"),
        tools=tools,
        free=args.free,
    )
    if args.output is None:
        sys.stdout.write(text_of(found))
        return 0
    output = args.output if args.output.is_absolute() else here / args.output
    if output.suffix == ".binpb":
        output.write_bytes(found.SerializeToString())
    else:
        output.write_text(text_of(found))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
