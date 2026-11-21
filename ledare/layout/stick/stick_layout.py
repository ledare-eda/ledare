"""The build actions that draw a block's layout from its stick diagram, a
step each (diagram.py; ledare/layout/layout.bzl, `block_layout`), but the
rows' step, a program of Rust's, `place_rows` (ledare/layout/rows/
place_rows.rs), which runs no Python:

    stick_layout declarations COMMON --stick-declarations=<program>
        --output=<declarations.binpb> --statements=<statements.binpb>
        [--subcell-depth=<the block's subcell_depth, 1 by default>]
    stick_layout expand COMMON --stick-expand=<program> --rows=<rows.binpb>
        --output=<expanded.binpb> --text=<expanded.txt>
    stick_layout draw COMMON --declarations=... --statements=...
        --rows=<rows.binpb> --expanded=<expanded.binpb>
        --gds=<out.gds> --cells=<out.binpb> --drawing=<out.binpb>
        --spice=<out.spice> --circuit=<out.binpb>
        [--child-cells=<a child's target>|<its cells.binpb> ...]
        [--subcells=<directory> --subcell-cells=<directory>]

where COMMON is what every step reads of the diagram and the variant:

    --block=<label> --variant=<name> --pdk=<pdk>
    --diagram=<block>.stk --descriptors=<the protos of the block's code>
    --pdks=<the block's PDKs> --pdk-descriptors=<pdk.proto's descriptors>
    --parameters-text=<the built parameters> --parameters=<in binary>
    --circuit-in=<the schematic's circuit> --images=<its nets' images>
    --pdk-descriptor=<the PDK's descriptor, binary>

`draw` writes what a Python layout's action writes (generate.py, `write`).
`place_rows` and `draw` place the rows alike, through the same Rust, and
`draw` fails where they differ, as the expansion read the rows that
`place_rows` wrote. A parent's `draw` is given each child's cells, a
`--child-cells` each, the binary Library that the child's own layout
action drew, which `place_rows` is given too (`--cells`): its rows of
cells place them, each found by its module's name (`Library.top`;
ledare/layout/child_cells.py, `ChildCell.of_library`), as instances of the
layout's cell, of the block that the circuit places there
(`Block.of_package`). A block's `draw` is given its subcells as
`place_rows` is, `--subcells`, the directory that `stick_declarations`
wrote, of their parts, and `--subcell-cells`, of the cells that their own
drawings drew (`diagram.subcells`), which its rows of cells place, each
alone in its row. A step that fails prints
why, at the diagram's places, saying which block's layout on which process
fails, and exits 1; nothing that reads the layout can then be built.

`draw` with `--script=<the script>` in place of `--diagram=` draws a
procedural layout, from what its host wrote, by its script mode
(ledare/layout/procedural/script_layout.py, `drawn_from`), needing
neither `--pdk-descriptors` nor `--images`.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf.message import Message

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, generate
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.errors import LayoutError
from ledare.layout.layout import Layout
from ledare.layout.procedural import script_layout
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
    parser.add_argument("step", choices=("declarations", "expand", "draw"))
    for flag in (
        "--block",
        "--variant",
        "--pdk",
        "--descriptors",
        "--pdks",
        "--parameters-text",
        "--parameters",
        "--circuit-in",
        "--pdk-descriptor",
    ):
        parser.add_argument(flag, required=True)
    # A diagram, its pdk.proto descriptors and its nets' images, which a
    # diagram's every step requires; or, for `draw` alone, a procedural
    # layout's script in place of the three.
    for flag in (
        "--diagram",
        "--pdk-descriptors",
        "--images",
        "--script",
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
    # A child's cells, "<target>|<path>", for each child of a parent: what
    # `draw` of a diagram's rows of cells places.
    parser.add_argument("--child-cells", action="append", default=[])
    # The block's subcells, as `place_rows` reads them: the directory that
    # `stick_declarations` wrote of their parts, and that of the cells that
    # their own drawings drew, which `draw` of the block's rows places.
    parser.add_argument("--subcells")
    parser.add_argument("--subcell-cells")
    # The block's `subcell_depth`, which the front end reads: the levels of
    # subcells that its diagram may nest, 1 where a subcell calls none.
    parser.add_argument("--subcell-depth", type=int, default=1)
    return parser


def children_of(arguments: Sequence[str]) -> ChildCells:
    """The children's cells that `--child-cells` arguments give, each
    "<target>|<path>", the child's target and the binary Library that its
    own layout action drew: each given by its module alone
    (`ChildCell.of_library`), from "<target>'s layout", as a row of cells
    finds it. A ValueError for an argument of no target or no path."""
    found: list[ChildCell] = []
    for argument in arguments:
        target, bar, path = argument.partition("|")
        if not bar or not target or not path:
            raise ValueError(
                f"--child-cells={argument}: give a child's target and its cells, "
                "<target>|<path>"
            )
        found.append(
            ChildCell.of_library(
                cell_pb2.Library.FromString(Path(path).read_bytes()),
                f"{target}'s layout",
            )
        )
    return ChildCells(found)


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
    """The variant's layout, of its circuit, with its rows placed again
    (`draw`), and its parameters, decoded by the descriptors of the block's
    protos. A parent's layout is of its circuit's blocks, each instance's
    its module's (`Block.of_package`), and given its children's cells
    (`children_of`), which its rows of cells place."""
    declared, statements = _required(args, "declarations", "statements")
    parameters = diagram.parameters_of(
        diagram_.descriptors, variant.message, variant.parameters.read_bytes()
    )
    # The PDK's descriptor, which the variant's files hold, as drawing
    # needs nothing else of the PDK's.
    pdk = Pdk(pdk_pb2.Pdk.FromString(variant.descriptor.read_bytes()))
    package = circuit_pb2.Package.FromString(variant.circuit.read_bytes())
    if (args.subcells is None) != (args.subcell_cells is None):
        raise SystemExit(
            "stick_layout draw: give --subcells and --subcell-cells together"
        )
    subcells = (
        diagram.subcells(Path(args.subcells), Path(args.subcell_cells))
        if args.subcells is not None and args.subcell_cells is not None
        else []
    )
    layout = Layout(
        Block.of_package(package), pdk, children_of(args.child_cells), subcells
    )
    native = diagram.place(
        layout,
        parameters,
        Declarations.FromString(Path(declared).read_bytes()),
        Statements.FromString(Path(statements).read_bytes()),
        diagram_.block,
    )
    return layout, parameters, native


def _script(args: argparse.Namespace) -> None:
    """`draw` of a procedural layout's script, from what its host wrote."""
    if args.step != "draw":
        raise SystemExit(
            f"stick_layout {args.step}: a procedural layout's host writes what "
            "this step writes of a diagram: give --diagram"
        )
    if args.child_cells:
        raise SystemExit(
            "stick_layout draw: a procedural layout draws a leaf block, which "
            "places no child's cells: give no --child-cells with --script"
        )
    declared, statements, rows, expanded, gds, cells, drawing, spice, circuit = (
        _required(
            args,
            "declarations",
            "statements",
            "rows",
            "expanded",
            "gds",
            "cells",
            "drawing",
            "spice",
            "circuit",
        )
    )
    layout = script_layout.drawn_from(
        diagram.Diagram(
            Path(args.script),
            Path(args.descriptors),
            tuple(args.pdks.split(",")),
            args.block,
            script=True,
        ),
        Path(args.parameters_text),
        Path(args.parameters),
        Path(args.circuit_in),
        Path(args.pdk_descriptor),
        script_layout.Outputs(
            Path(declared), Path(statements), Path(rows), Path(expanded)
        ),
    )
    generate.write(layout, generate.Outputs(gds, cells, drawing, spice, circuit))


def run(args: argparse.Namespace) -> None:
    """The step that `args` name, which raises what fails."""
    if args.script is not None:
        _script(args)
        return
    _required(args, "diagram", "pdk_descriptors", "images")
    if args.child_cells and args.step != "draw":
        # The placed rows carry the cells' pins, which is all that the
        # front end and the expansion read of them.
        raise SystemExit(
            f"stick_layout {args.step}: only `draw` places the children's "
            "cells: give --child-cells to it alone"
        )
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
            args.subcell_depth,
        )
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
                f"place_rows placed and Stick's expansion read ({rows}): the "
                "two place them through the same Rust, so this is a fault of "
                "Ledare's"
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
        kind = "procedural layout" if args.script is not None else "stick diagram"
        print(
            f"The layout of {args.block} on {args.pdk} can't be drawn from its "
            f"{kind}, {Path(args.script or args.diagram).name} (step {args.step}): "
            "nothing that reads the layout can be built until it can.\n"
            f"{error}",
            file=sys.stderr,
        )
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
