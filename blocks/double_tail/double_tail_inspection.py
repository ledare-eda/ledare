# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Inspect intent-selected route pairs of the double tail: the inputs', the
integrating nodes' and the outputs' routes, each against its mirror image,
as its stick diagram draws them, at the double tail's parameters on the
PDK, its build's steps run in the process (`DiagramLayout`), or as the
procedural layout draws them (`--layout=procedural`), the block
`double_tail_procedural`'s, at its parameters, drawn in the process
through `ScriptLayout`; or at those of `--parameters-file`. Each draws by
the drawing program, as the build's actions draw, and reads back what it
wrote: what the lowering drew of each thing (`--drawn`) and the rows that
it drew on (`--lowered-rows`)."""

import argparse
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ledare import block as block_lib
from ledare import parameters
from ledare.layout import gds
from ledare.layout.drawers import diagram_drawer, script_drawer
from ledare.layout.routing.inspection import Frame, describe, inspect
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdk_lib

DOUBLE_TAIL = block_lib.load("//blocks/double_tail:double_tail")
DOUBLE_TAIL_PROCEDURAL = block_lib.load("//blocks/double_tail:double_tail_procedural")
double_tail = DOUBLE_TAIL.generator


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _load_pdk(name: str, entries: Sequence[str]) -> pdk_lib.Pdk:
    manifests: dict[str, str] = {}
    for entry in entries:
        pdk_name, sep, rlocation = entry.partition("=")
        if not sep or not pdk_name or not rlocation:
            raise ValueError(
                f"expected --pdk-manifest=<name>=<rlocationpath>, got {entry!r}"
            )
        manifests[pdk_name] = rlocation
    if name not in manifests:
        available = ", ".join(sorted(manifests)) or "none"
        raise ValueError(
            f"no --pdk-manifest given for PDK {name!r} (given: {available})"
        )
    return pdk_lib.from_manifest(_runfile(manifests[name]))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("pdk", help="short PDK name (must match a --pdk-manifest)")
    parser.add_argument(
        "--pdk-manifest",
        action="append",
        default=[],
        dest="pdk_manifests",
        metavar="NAME=RLOCATION",
        help="runfiles PdkManifest for a PDK, as <name>=<rlocationpath>, which BUILD gives",
    )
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
    parser.add_argument(
        "--draw",
        required=True,
        help="the drawing program, //ledare/layout/draw:draw, which draws either "
        "layout as the build's actions do, by its rlocation path, which BUILD "
        "gives (`bazel run` supplies it)",
    )
    args = parser.parse_args()
    if not args.out.is_absolute():
        parser.error("--out must be absolute")
    try:
        pdk = _load_pdk(args.pdk, args.pdk_manifests)
    except ValueError as error:
        parser.error(str(error))
    if args.parameters_file is None:
        described = DOUBLE_TAIL if args.layout == "diagram" else DOUBLE_TAIL_PROCEDURAL
        p = described.parameters(args.pdk, DoubleTailParameters)
    elif not args.parameters_file.is_absolute():
        parser.error("--parameters-file must be absolute")
    else:
        p = parameters.read_file(
            args.parameters_file,
            DoubleTailParameters,
            str(args.parameters_file),
        )
    draw = _runfile(args.draw)
    drawn: diagram_drawer.DrawnLayout
    if args.layout == "diagram":
        drawn = diagram_drawer.DiagramLayout(
            double_tail,
            diagram.Diagram(
                _runfile(args.diagram),
                _runfile(args.diagram_descriptors),
                tuple(DOUBLE_TAIL.processes),
                "//blocks/double_tail:double_tail",
            ),
            diagram.Programs(
                _runfile(args.stick_declarations),
                _runfile(args.stick_expand),
                _runfile(args.pdk_descriptors),
                draw,
            ),
        ).drawn(p, pdk)
    else:
        drawn = script_drawer.ScriptLayout(
            double_tail,
            diagram.Diagram(
                _runfile(args.script),
                _runfile(args.descriptors),
                tuple(DOUBLE_TAIL_PROCEDURAL.processes),
                "//blocks/double_tail:double_tail_procedural",
                script=True,
            ),
            _runfile(args.host),
            draw_program=draw,
        ).drawn(p, pdk)
    rows = drawn.lowered_rows
    assert rows is not None
    # Native rows explicitly use the vertical axis x=0. Intent selects nets.
    frame = Frame("mirror_x", 0, 0)
    args.out.mkdir(parents=True, exist_ok=True)
    for net in ("inp", "fn", "outp"):
        report = inspect(
            drawn.schematic,
            drawn.lowered,
            rows,
            net=net,
            frame=frame,
            layers=("m1", "m2", "m3", "m4", "via1", "via2", "via3"),
            radius_nm=args.radius_nm,
        )
        (args.out / (net + ".txtpb")).write_text(text_format.MessageToString(report))
        print(describe(report), flush=True)
    gds.write(drawn.cell, drawn.tech, args.out / "layout.gds")


if __name__ == "__main__":
    main()
