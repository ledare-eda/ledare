"""The build actions that draw a block's layout from its stick diagram, a
step each (diagram.py; ledare/layout/layout.bzl, `block_layout`), but the
rows' step, a program of Rust's, `place_rows` (ledare/layout/rows/
place_rows.rs), and the drawing, the drawing program's (ledare/layout/draw),
which run no Python:

    stick_layout declarations COMMON --stick-declarations=<program>
        --output=<declarations.binpb> --statements=<statements.binpb>
        [--subcell-depth=<the block's subcell_depth, 1 by default>]
        [--subcells=<directory> --parts=<directory> --source=<directory>]
    stick_layout expand COMMON --stick-expand=<program> --rows=<rows.binpb>
        --output=<expanded.binpb> --text=<expanded.txt>
        [--part=<part.binpb> [--callee=<part.binpb> ...] | --subcells=<directory>]

where COMMON is what every step reads of the diagram and the variant:

    --block=<label> --variant=<name> --pdk=<pdk>
    --diagram=<block>.stk --descriptors=<the protos of the block's code>
    --pdks=<the block's PDKs> --pdk-descriptors=<pdk.proto's descriptors>
    --parameters-text=<the built parameters> --parameters=<in binary>
    --circuit-in=<the schematic's circuit> --images=<its nets' images>
    --pdk-descriptor=<the PDK's descriptor, binary>

A diagram's subcells (stick_format.md, "Subcells") are drawn by chains of
their own, which the build gives what the front end wrote:
`declarations` given `--subcells`, `--parts` and `--source` writes each
subcell's files in `--subcells`' `level_<k>/<def>/`, at its level k, at
most the block's `--subcell-depth`, the parts that the block's own layout
calls, level 1's, apart in `--parts`, and the block's own
declarations and statements of its derived source, which it writes into
the directory `--source`, named as the diagram where it is the diagram
itself, else `layout` (`diagram.declarations`). A subcell's `expand` is
given its derived source as `--diagram` and its part (`--part`), and each
subcell that it calls, the level below its own, its part, a `--callee`
each; the block's own `expand` is given the directory of its derived
source as `--diagram` and the directory of those parts (`--subcells`). A
subcell's steps name it and a line of its derived source in what they
say, `ringed:12`, and the block's own its derived source's name,
`layout:17` where that isn't the diagram, never the diagram at a line that
holds another statement. A step that fails prints why, at the diagram's
places, saying which block's layout on which process fails, and exits 1;
nothing that reads the layout can then be built (`failed`).

Its `draw` step, which the build's actions ran until the drawing program
took its place (proposals/layout_in_rust.md, step 7b), is
ledare/layout/draw/draw_reference.py's since step 8b, the Python drawing
that draw_test holds the program to. It takes this program's command line
and its failure's words (`parser`, `required`, `diagram_of`, `part_of`,
`refuse_subcell_flags`, `diagram_and_variant`, `FAILURES`, `failed`), as
the program does, so that `parser` holds the `draw` step's flags and its
usage is the one that the program says.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from pathlib import Path

from ledare.layout.errors import LayoutError
from ledare.layout.model import part_pb2
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.stick import diagram

# What a step prints as its failure, at the diagram's places, and exits 1
# (`failed`); anything else is a fault of Ledare's, which ends the step in
# a traceback.
FAILURES = (LayoutError, ConstraintError, ValueError)


def parser() -> argparse.ArgumentParser:
    """The steps' command line, `draw`'s among them, which
    draw/draw_reference.py parses, and whose usage the drawing program
    says alike."""
    found = argparse.ArgumentParser(prog="stick_layout")
    found.add_argument("step", choices=("declarations", "expand", "draw"))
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
        found.add_argument(flag, required=True)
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
        "--drawn-circuit",
        "--circuit",
        "--choices",
        "--drawn",
        "--lowered-rows",
    ):
        found.add_argument(flag)
    # A child's cells, "<target>|<path>", for each child of a parent: what
    # `draw` of a diagram's rows of cells places.
    found.add_argument("--child-cells", action="append", default=[])
    # The block's subcells, as `place_rows` reads them: the directory of
    # the parts that the block's own layout calls, and that of the cells
    # that their own drawings drew, which `expand` and `draw` of the
    # block's rows read; or, of `declarations`, the directories that the
    # front end writes, of the subcells' files and of those parts, and the
    # block's own layout's derived source.
    found.add_argument("--subcells")
    found.add_argument("--subcell-cells")
    found.add_argument("--parts")
    found.add_argument("--source")
    # A subcell's part, of `expand` and `draw` of its derived source, and
    # each subcell that it calls: its part, of `expand`, "<part>", and its
    # part and its cells, of `draw`, "<part>|<cells>".
    found.add_argument("--part")
    found.add_argument("--callee", action="append", default=[])
    # The block's `subcell_depth`, which the front end reads: the levels of
    # subcells that its diagram may nest, 1 where a subcell calls none.
    found.add_argument("--subcell-depth", type=int, default=1)
    return found


def required(args: argparse.Namespace, *names: str) -> list[str]:
    """The values of `names`, which the step requires."""
    missing = [n for n in names if getattr(args, n) is None]
    if missing:
        raise SystemExit(
            f"stick_layout {args.step}: give "
            + ", ".join("--" + n.replace("_", "-") for n in missing)
        )
    return [getattr(args, n) for n in names]


def diagram_of(args: argparse.Namespace) -> Path:
    """The diagram that `--diagram` gives: the file, or, of the block's own
    `expand` and `draw`, the directory of its own layout's derived source,
    which holds it under its name (`diagram.derived_source`)."""
    given = Path(args.diagram)
    return diagram.derived_source(given) if given.is_dir() else given


def part_of(args: argparse.Namespace) -> part_pb2.Part | None:
    """The part of the subcell whose derived source `--diagram` is, given
    by `--part`, or None for the block's own layout."""
    if args.part is None:
        return None
    return part_pb2.Part.FromString(Path(args.part).read_bytes())


def refuse_subcell_flags(args: argparse.Namespace) -> None:
    """Refuses a subcell's flags that no step takes together: `--part` with
    `--subcells`, and a `--callee` without `--part`."""
    if args.part is not None and args.subcells is not None:
        raise SystemExit(
            f"stick_layout {args.step}: --part and --subcells: a drawing is a "
            "subcell's or the block's own layout's, a subcell's callees given a "
            "--callee each"
        )
    if args.callee and args.part is None:
        raise SystemExit(
            f"stick_layout {args.step}: --callee without --part: a callee is "
            "given to the subcell that calls it"
        )


def diagram_and_variant(
    args: argparse.Namespace, part: part_pb2.Part | None
) -> tuple[diagram.Diagram, diagram.Variant]:
    """The diagram that the step reads, a subcell's derived source of
    `part`'s where given, and the variant's files."""
    diagram_ = diagram.Diagram(
        diagram_of(args),
        Path(args.descriptors),
        tuple(args.pdks.split(",")),
        args.block,
        subcell=part.name if part is not None else "",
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
    return diagram_, variant


def _subcells(args: argparse.Namespace) -> diagram.Subcells | None:
    """What `declarations` writes of the diagram's subcells, `--subcells`,
    `--parts` and `--source`, given together, or None where none is."""
    given = (args.subcells, args.parts, args.source)
    if all(g is None for g in given):
        return None
    if any(g is None for g in given):
        raise SystemExit(
            "stick_layout declarations: give --subcells, --parts and --source together"
        )
    return diagram.Subcells(Path(args.subcells), Path(args.parts), Path(args.source))


def run(args: argparse.Namespace) -> None:
    """The step that `args` name, which raises what fails."""
    if args.step == "draw":
        raise SystemExit(
            "stick_layout draw: the drawing program draws a layout "
            "(//ledare/layout/draw:draw), as the build's actions run it"
        )
    refuse_subcell_flags(args)
    if args.script is not None:
        raise SystemExit(
            f"stick_layout {args.step}: a procedural layout's host writes what "
            "this step writes of a diagram: give --diagram"
        )
    required(args, "diagram", "pdk_descriptors", "images")
    if args.child_cells:
        # The placed rows carry the cells' pins, which is all that the
        # front end and the expansion read of them.
        raise SystemExit(
            f"stick_layout {args.step}: only `draw` places the children's "
            "cells: give --child-cells to it alone"
        )
    if args.part is not None and args.step == "declarations":
        raise SystemExit(
            "stick_layout declarations: the front end reads the whole diagram, "
            "and writes each subcell's part: give --part to `expand` and `draw`"
        )
    diagram_, variant = diagram_and_variant(args, part_of(args))

    def programs(declarations: str = "", expand: str = "") -> diagram.Programs:
        return diagram.Programs(
            Path(declarations), Path(expand), Path(args.pdk_descriptors)
        )

    if args.step == "declarations":
        program, output, statements = required(
            args, "stick_declarations", "output", "statements"
        )
        diagram.declarations(
            programs(declarations=program),
            diagram_,
            variant,
            Path(output),
            Path(statements),
            args.subcell_depth,
            _subcells(args),
        )
    else:
        program, rows, output, text = required(
            args, "stick_expand", "rows", "output", "text"
        )
        diagram.expand(
            programs(expand=program),
            diagram_,
            variant,
            Path(rows),
            Path(output),
            Path(text),
            part=Path(args.part) if args.part is not None else None,
            subcells=Path(args.subcells) if args.subcells is not None else None,
            callees=[Path(callee) for callee in args.callee],
        )


def failed(args: argparse.Namespace, error: Exception) -> int:
    """Prints why the step that `args` name failed, `error`, saying which
    block's layout on which process can't be drawn from what, and gives its
    exit status, 1."""
    kind = "procedural layout" if args.script is not None else "stick diagram"
    part = part_of(args)
    name = Path(args.script) if args.script is not None else diagram_of(args)
    if part is not None:
        what = f"its {kind}'s subcell {part.name}"
    elif name.name == diagram.ROOT:
        what = f"its {kind}'s own layout, apart from its subcells"
    else:
        what = f"its {kind}, {name.name}"
    print(
        f"The layout of {args.block} on {args.pdk} can't be drawn from "
        f"{what} (step {args.step}): nothing that reads the layout can be "
        "built until it can.\n"
        f"{error}",
        file=sys.stderr,
    )
    return 1


def main(argv: Sequence[str]) -> int:
    args = parser().parse_args(argv)
    try:
        run(args)
    except FAILURES as error:
        return failed(args, error)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
