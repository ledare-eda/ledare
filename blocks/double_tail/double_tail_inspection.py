"""Inspect intent-selected route pairs of the double tail: the inputs', the
integrating nodes' and the outputs' routes, each against its mirror image,
as its stick diagram draws them, at the double tail's parameters on the
PDK, its build's steps run in the process (`DiagramLayout`), or as the
procedural layout draws them (`--layout=procedural`), the block
`double_tail_procedural`'s, at its parameters, drawn in the process
through `ScriptLayout`; each gives what the lowering drew of each thing;
or at those of `--parameters-file`."""

import argparse
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from blocks.double_tail import (
    double_tail_parameters,
    double_tail_procedural_parameters,
)
from blocks.double_tail.double_tail import double_tail
from blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ledare import parameters
from ledare.layout import gds
from ledare.layout.cell import Cell
from ledare.layout.layout import Layout
from ledare.layout.procedural import script_layout
from ledare.layout.routing.inspection import Frame, describe, inspect
from ledare.layout.routing.lowered import DrawnGraph
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdks


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pdk", choices=("gf180mcuD", "sky130A"))
    parser.add_argument(
        "--layout",
        choices=("diagram", "procedural"),
        default="diagram",
        help="the double tail's layout, drawn from its stick diagram, or the "
        "procedural one, double_tail_procedural's",
    )
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--radius-nm", type=int, default=1000)
    parser.add_argument(
        "--parameters-file",
        type=Path,
        help="other parameters than the layout's block's on the PDK, an absolute path",
    )
    # The procedural layout's script, the descriptor set of its block's
    # code's protos and the host, by their rlocation paths, which BUILD
    # gives.
    parser.add_argument("--script", required=True)
    parser.add_argument("--descriptors", required=True)
    parser.add_argument("--host", required=True)
    # The double tail's diagram, the descriptor set of its parameters and
    # Stick's programs, by their rlocation paths, which BUILD gives.
    parser.add_argument("--diagram", required=True)
    parser.add_argument("--diagram-descriptors", required=True)
    parser.add_argument("--stick-declarations", required=True)
    parser.add_argument("--stick-expand", required=True)
    parser.add_argument("--pdk-descriptors", required=True)
    args = parser.parse_args()
    if not args.out.is_absolute():
        parser.error("--out must be absolute")
    if args.parameters_file is None:
        library = (
            double_tail_parameters
            if args.layout == "diagram"
            else double_tail_procedural_parameters
        )
        p = library.parameters(args.pdk)
    elif not args.parameters_file.is_absolute():
        parser.error("--parameters-file must be absolute")
    else:
        p = parameters.parse(
            args.parameters_file.read_text(),
            DoubleTailParameters,
            str(args.parameters_file),
        )
    pdk = pdks.load(args.pdk)
    target: Layout
    drawn: DrawnGraph
    if args.layout == "diagram":
        drawing = diagram.DiagramLayout(
            double_tail,
            diagram.Diagram(
                _runfile(args.diagram),
                _runfile(args.diagram_descriptors),
                tuple(double_tail_parameters.PROCESSES),
                "//blocks/double_tail:double_tail",
            ),
            diagram.Programs(
                _runfile(args.stick_declarations),
                _runfile(args.stick_expand),
                _runfile(args.pdk_descriptors),
            ),
        ).drawn_by_python(p, pdk)
        target, drawn, native = drawing.layout, drawing.lowered, drawing.lowered.native
        assert native is not None
        cell: Cell = target.cell
    else:
        layout = script_layout.ScriptLayout(
            double_tail,
            diagram.Diagram(
                _runfile(args.script),
                _runfile(args.descriptors),
                tuple(double_tail_procedural_parameters.PROCESSES),
                "//blocks/double_tail:double_tail_procedural",
                script=True,
            ),
            _runfile(args.host),
        )
        made = layout.drawn_by_python(p, pdk)
        target, drawn, native = made.layout, made.lowered, made.lowered.native
        assert native is not None
        cell = target.cell
    # Native rows explicitly use the vertical axis x=0. Intent selects nets.
    frame = Frame("mirror_x", 0, 0)
    args.out.mkdir(parents=True, exist_ok=True)
    for net in ("inp", "fn", "outp"):
        report = inspect(
            target.schematic,
            drawn,
            native,
            net=net,
            frame=frame,
            layers=("m1", "m2", "m3", "m4", "via1", "via2", "via3"),
            radius_nm=args.radius_nm,
        )
        (args.out / (net + ".txtpb")).write_text(text_format.MessageToString(report))
        print(describe(report), flush=True)
    gds.write(cell, target.tech, args.out / "layout.gds")


if __name__ == "__main__":
    main()
