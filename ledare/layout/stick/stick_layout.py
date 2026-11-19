"""The build actions that draw a block's layout from its stick diagram, a
step each (diagram.py; ledare/layout/layout.bzl, `block_layout`):

    stick_layout declarations COMMON --stick-declarations=<program>
        --output=<declarations.binpb> --statements=<statements.binpb>
    stick_layout rows COMMON --declarations=<declarations.binpb>
        --statements=<statements.binpb> --output=<rows.binpb>
    stick_layout expand COMMON --stick-expand=<program> --rows=<rows.binpb>
        --output=<expanded.binpb> --text=<expanded.txt>
    stick_layout draw COMMON --declarations=... --statements=...
        --rows=<rows.binpb> --expanded=<expanded.binpb>
        --gds=<out.gds> --cells=<out.binpb> --drawing=<out.binpb>
        --spice=<out.spice> --circuit=<out.binpb>

where COMMON is what every step reads of the diagram and the variant:

    --block=<label> --variant=<name> --pdk=<pdk>
    --diagram=<block>.stk --descriptors=<the protos of the block's code>
    --pdks=<the block's PDKs> --pdk-descriptors=<pdk.proto's descriptors>
    --parameters-text=<the built parameters> --parameters=<in binary>
    --circuit-in=<the schematic's circuit> --images=<its nets' images>
    --pdk-descriptor=<the PDK's descriptor, binary>

`draw` writes what a Python layout's action writes (generate.py, `write`).
`rows` and `draw` place the rows alike, and `draw` fails where they differ,
as the expansion read the rows that `rows` wrote. A step that fails prints
why, at the diagram's places, saying which block's layout on which process
fails, and exits 1; nothing that reads the layout can then be built.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf.message import Message

from ledare.circuit import circuit_pb2
from ledare.layout import generate
from ledare.layout.errors import LayoutError
from ledare.layout.layout import Layout
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.rows.native import NativeRows
from ledare.layout.statements_pb2 import Statements
from ledare.layout.stick import diagram
from ledare.layout.stick.expansion import expansion_pb2
from ledare.pdk import pdk_pb2
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block


def _parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="stick_layout")
    parser.add_argument("step", choices=("declarations", "rows", "expand", "draw"))
    for flag in (
        "--block",
        "--variant",
        "--pdk",
        "--diagram",
        "--descriptors",
        "--pdks",
        "--pdk-descriptors",
        "--parameters-text",
        "--parameters",
        "--circuit-in",
        "--images",
        "--pdk-descriptor",
    ):
        parser.add_argument(flag, required=True)
    for flag in (
        "--stick-declarations",
        "--stick-expand",
        "--declarations",
        "--statements",
        "--rows",
        "--expanded",
        "--output",
        "--text",
        "--gds",
        "--cells",
        "--drawing",
        "--spice",
        "--circuit",
    ):
        parser.add_argument(flag)
    return parser


def _required(args: argparse.Namespace, *names: str) -> list[str]:
    """The values of `names`, which the step requires."""
    missing = [n for n in names if getattr(args, n) is None]
    if missing:
        raise SystemExit(
            f"stick_layout {args.step}: give "
            + ", ".join("--" + n.replace("_", "-") for n in missing)
        )
    return [getattr(args, n) for n in names]


def _placed(
    args: argparse.Namespace, diagram_: diagram.Diagram, variant: diagram.Variant
) -> tuple[Layout, Message, NativeRows]:
    """The variant's layout, of its circuit, with its rows placed (steps 2
    and 4), and its parameters, decoded by the descriptors of the block's
    protos."""
    declared, statements = _required(args, "declarations", "statements")
    parameters = diagram.parameters_of(
        diagram_.descriptors, variant.message, variant.parameters.read_bytes()
    )
    # The PDK's descriptor, which the variant's files hold, as drawing
    # needs nothing else of the PDK's.
    pdk = Pdk(pdk_pb2.Pdk.FromString(variant.descriptor.read_bytes()))
    package = circuit_pb2.Package.FromString(variant.circuit.read_bytes())
    layout = Layout(Block(package), pdk)
    native = diagram.place(
        layout,
        parameters,
        Declarations.FromString(Path(declared).read_bytes()),
        Statements.FromString(Path(statements).read_bytes()),
        diagram_.block,
    )
    return layout, parameters, native


def run(args: argparse.Namespace) -> None:
    """The step that `args` name, which raises what fails."""
    diagram_ = diagram.Diagram(
        Path(args.diagram),
        Path(args.descriptors),
        tuple(args.pdks.split(",")),
        args.block,
    )
    variant = diagram.Variant(
        name=args.variant,
        pdk=args.pdk,
        message=diagram.message_of(
            Path(args.parameters_text).read_text(), args.parameters_text
        ),
        parameters=Path(args.parameters),
        circuit=Path(args.circuit_in),
        images=Path(args.images),
        descriptor=Path(args.pdk_descriptor),
    )

    def programs(declarations: str = "", expand: str = "") -> diagram.Programs:
        return diagram.Programs(
            Path(declarations), Path(expand), Path(args.pdk_descriptors)
        )

    if args.step == "declarations":
        program, output, statements = _required(
            args, "stick_declarations", "output", "statements"
        )
        diagram.declarations(
            programs(declarations=program),
            diagram_,
            variant,
            Path(output),
            Path(statements),
        )
    elif args.step == "rows":
        (output,) = _required(args, "output")
        _, _, native = _placed(args, diagram_, variant)
        Path(output).write_bytes(diagram.rows_of(native))
    elif args.step == "expand":
        program, rows, output, text = _required(
            args, "stick_expand", "rows", "output", "text"
        )
        diagram.expand(
            programs(expand=program),
            diagram_,
            variant,
            Path(rows),
            Path(output),
            Path(text),
        )
    else:
        rows, expanded, gds, cells, drawing, spice, circuit = _required(
            args, "rows", "expanded", "gds", "cells", "drawing", "spice", "circuit"
        )
        layout, parameters, native = _placed(args, diagram_, variant)
        if diagram.rows_of(native) != Path(rows).read_bytes():
            raise RuntimeError(
                f"{args.block}: its rows placed again differ from those that "
                f"Stick's expansion read ({rows}): the rows' placement isn't "
                "deterministic"
            )
        diagram.draw(
            layout,
            parameters,
            native,
            expansion_pb2.Expanded.FromString(Path(expanded).read_bytes()),
            diagram_,
        )
        generate.write(layout, generate.Outputs(gds, cells, drawing, spice, circuit))


def main(argv: Sequence[str]) -> int:
    args = _parser().parse_args(argv)
    try:
        run(args)
    except (LayoutError, ConstraintError, ValueError) as error:
        print(
            f"The layout of {args.block} on {args.pdk} can't be drawn from its "
            f"stick diagram, {Path(args.diagram).name} (step {args.step}): "
            "nothing that reads the layout can be built until it can.\n"
            f"{error}",
            file=sys.stderr,
        )
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
