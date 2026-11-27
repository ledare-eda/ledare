"""The build actions that draw a block's layout from its stick diagram, a
step each (diagram.py; ledare/layout/layout.bzl, `block_layout`), but the
rows' step, a program of Rust's, `place_rows` (ledare/layout/rows/
place_rows.rs), which runs no Python:

    stick_layout declarations COMMON --stick-declarations=<program>
        --output=<declarations.binpb> --statements=<statements.binpb>
        [--subcell-depth=<the block's subcell_depth, 1 by default>]
        [--subcells=<directory> --parts=<directory> --source=<directory>]
    stick_layout expand COMMON --stick-expand=<program> --rows=<rows.binpb>
        --output=<expanded.binpb> --text=<expanded.txt>
        [--part=<part.binpb> [--callee=<part.binpb> ...] | --subcells=<directory>]
    stick_layout draw COMMON --declarations=... --statements=...
        --rows=<rows.binpb> --expanded=<expanded.binpb>
        --gds=<out.gds> --cells=<out.binpb> --drawing=<out.binpb>
        --drawn-circuit=<out.binpb> --circuit=<out.binpb> [--choices=<out.txtpb>]
        [--child-cells=<a child's target>|<its cells.binpb> ...]
        [--subcells=<directory> --subcell-cells=<directory>]
    stick_layout draw COMMON --declarations=... --statements=...
        --rows=<rows.binpb> --expanded=<expanded.binpb> --part=<part.binpb>
        --cells=<out.binpb> --drawing=<out.binpb> [--choices=<out.txtpb>]
        [--child-cells=<a child's target>|<its cells.binpb> ...]
        [--callee=<part.binpb>|<cells.binpb> ...]
    stick_layout draw SCRIPT ... (either of the two `draw`s above, but for
        --choices)

where COMMON is what every step reads of the diagram and the variant:

    --block=<label> --variant=<name> --pdk=<pdk>
    --diagram=<block>.stk --descriptors=<the protos of the block's code>
    --pdks=<the block's PDKs> --pdk-descriptors=<pdk.proto's descriptors>
    --parameters-text=<the built parameters> --parameters=<in binary>
    --circuit-in=<the schematic's circuit> --images=<its nets' images>
    --pdk-descriptor=<the PDK's descriptor, binary>

and SCRIPT is COMMON with `--script=<block>.stk.star` for `--diagram`, and
neither `--pdk-descriptors` nor `--images`.

`draw` writes what a Python layout's action writes (generate.py, `write`),
and, given `--choices`, what its lowering chose, in the diagram's names, as
text (`diagram.chosen`; ledare/layout/stick/choices.proto), which the build
gives every drawing of a diagram's, a subcell's among them.
`place_rows` and `draw` place the rows alike, through the same Rust, and
`draw` fails where they differ, as the expansion read the rows that
`place_rows` wrote. A parent's `draw` is given each child's cells, a
`--child-cells` each, the binary Library that the child's own layout
action drew, which `place_rows` is given too (`--cells`): its rows of
cells place them, each found by its module's name (`Library.top`;
ledare/layout/child_cells.py, `ChildCell.of_library`), as instances of the
layout's cell, of the block that the circuit places there
(`Block.of_package`).

A diagram's subcells (stick_format.md, "Subcells") are drawn by chains of
their own, which the build gives what the front end wrote:
`declarations` given `--subcells`, `--parts` and `--source` writes each
subcell's files in `--subcells`' `level_<k>/<def>/`, at its level k, at
most the block's `--subcell-depth`, the parts that the block's own layout
calls, level 1's, apart in `--parts`, and the block's own
declarations and statements of its derived source, which it writes into
the directory `--source`, named as the diagram where it is the diagram
itself, else `layout` (`diagram.declarations`). A subcell's `expand` and
`draw` are given its derived source as `--diagram` and its part
(`--part`), and each subcell that it calls, the level below its own, a
`--callee` each, its part to `expand`, its part and the cells that its own
drawing drew to `draw` (`diagram.callees`), which its rows of cells place
as the block's place level 1's; its `draw` writes its cells, its Drawing
and its choices alone, which no file of the block's holds until its
placer flattens it. The block's own
`expand` is given the directory of its derived source as `--diagram` and
the directory of those parts (`--subcells`), and its `draw` also the
cells that the subcells' drawings drew (`--subcell-cells`,
`diagram.subcells`), which its rows of cells place, each alone in its row,
as `place_rows` is. A subcell's steps name it and a line of its derived
source in what they say, `ringed:12`, and the block's own its derived
source's name, `layout:17` where that isn't the diagram, never the
diagram at a line that holds another statement. A step that fails prints why, at the diagram's places,
saying which block's layout on which process fails, and exits 1; nothing
that reads the layout can then be built.

`draw` with `--script=<the script>` in place of `--diagram=` draws a
procedural layout, from what its host wrote, by its script mode
(ledare/layout/procedural/script_layout.py, `drawn_from`), needing
neither `--pdk-descriptors` nor `--images`, and writing no `--choices`,
which are a diagram's names; a parent's given each child's cells, a
`--child-cells` each, as a diagram's is, which the host is given too
(`--cells`). A script's subcells (procedural_layouts.md, "Subcells") are
drawn as a diagram's derived sources are, from what the host's subcell's
run wrote: a subcell's `draw` given its part (`--part`) and its callees'
parts and cells (`--callee`), writing its cells and its Drawing alone, and
the block's own given level 1's parts and their cells (`--subcells`,
`--subcell-cells`), the `--parts` of the host's plan.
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
from ledare.layout.model import part_pb2
from ledare.layout.procedural import script_layout
from ledare.layout.routing.lowering import messages as lowering_messages
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.rows import placement_pb2
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.rows.native import NativeRows
from ledare.layout.statements_pb2 import Statements
from ledare.layout.stick import diagram, diagram_choices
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
        "--drawn-circuit",
        "--circuit",
        "--choices",
        "--drawn",
        "--lowered-rows",
    ):
        parser.add_argument(flag)
    # A child's cells, "<target>|<path>", for each child of a parent: what
    # `draw` of a diagram's rows of cells places.
    parser.add_argument("--child-cells", action="append", default=[])
    # The block's subcells, as `place_rows` reads them: the directory of
    # the parts that the block's own layout calls, and that of the cells
    # that their own drawings drew, which `expand` and `draw` of the
    # block's rows read; or, of `declarations`, the directories that the
    # front end writes, of the subcells' files and of those parts, and the
    # block's own layout's derived source.
    parser.add_argument("--subcells")
    parser.add_argument("--subcell-cells")
    parser.add_argument("--parts")
    parser.add_argument("--source")
    # A subcell's part, of `expand` and `draw` of its derived source, and
    # each subcell that it calls: its part, of `expand`, "<part>", and its
    # part and its cells, of `draw`, "<part>|<cells>".
    parser.add_argument("--part")
    parser.add_argument("--callee", action="append", default=[])
    # The block's `subcell_depth`, which the front end reads: the levels of
    # subcells that its diagram may nest, 1 where a subcell calls none.
    parser.add_argument("--subcell-depth", type=int, default=1)
    return parser


def children_of(arguments: Sequence[str]) -> ChildCells:
    """The children's cells that `--child-cells` arguments give, each
    "<target>|<path>", the child's target and the binary Library that its
    own layout action drew: each given by its module alone
    (`ChildCell.of_library`), from "<target>'s layout", as a row of cells
    finds it. A ValueError for an argument of no target or no path, and for
    cells that hold a subcell's cell: a child's own layout flattens its
    subcells, so that no child's cells hold one, and the layout would take
    the cell for a subcell of its own (layout.py's `_flattened`), naming its
    nets as its placer's."""
    found: list[ChildCell] = []
    for argument in arguments:
        # At its last `|`, as a target may hold one, a child's drawn in a
        # tool's process named by its source, and no path that the build
        # gives does (Sol's review of !1379).
        target, bar, path = argument.rpartition("|")
        if not bar or not target or not path:
            raise ValueError(
                f"--child-cells={argument}: give a child's target and its cells, "
                "<target>|<path>"
            )
        library = cell_pb2.Library.FromString(Path(path).read_bytes())
        held = [
            c.name
            for c in library.cells
            if c.HasField("geometry") and c.geometry.subcell
        ]
        if held:
            raise ValueError(
                f"--child-cells={argument}: its cells hold a subcell's cell, "
                f"{', '.join(held)}, which a child's own layout flattens: give the cells "
                "that the child's layout drew"
            )
        found.append(ChildCell.of_library(library, f"{target}'s layout"))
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


def _diagram(args: argparse.Namespace) -> Path:
    """The diagram that `--diagram` gives: the file, or, of the block's own
    `expand` and `draw`, the directory of its own layout's derived source,
    which holds it under its name (`diagram.derived_source`)."""
    given = Path(args.diagram)
    return diagram.derived_source(given) if given.is_dir() else given


def _part(args: argparse.Namespace) -> part_pb2.Part | None:
    """The part of the subcell whose derived source `--diagram` is, given
    by `--part`, or None for the block's own layout."""
    if args.part is None:
        return None
    return part_pb2.Part.FromString(Path(args.part).read_bytes())


def _placed(
    args: argparse.Namespace,
    diagram_: diagram.Diagram,
    variant: diagram.Variant,
    part: part_pb2.Part | None,
) -> tuple[Layout, Message, NativeRows]:
    """The variant's layout, of its circuit, with its rows placed again
    (`draw`), and its parameters, decoded by the descriptors of the block's
    protos. A parent's layout is of its circuit's blocks, each instance's
    its module's (`Block.of_package`), and given its children's cells
    (`children_of`), which its rows of cells place; the block's own given
    its subcells (`diagram.subcells`), and a subcell's own drawing its
    part, a cut of the block's whole circuit (`Layout.part`)."""
    declared, statements = _required(args, "declarations", "statements")
    parameters = diagram.parameters_of(
        diagram_.descriptors, variant.message, variant.parameters.read_bytes()
    )
    # The PDK's descriptor, which the variant's files hold, as drawing
    # needs nothing else of the PDK's.
    pdk = Pdk(pdk_pb2.Pdk.FromString(variant.descriptor.read_bytes()))
    package = circuit_pb2.Package.FromString(variant.circuit.read_bytes())
    layout = Layout(
        Block.of_package(package),
        pdk,
        children_of(args.child_cells),
        _subcells_given(args, part),
        part=part,
    )
    native = diagram.place(
        layout,
        parameters,
        Declarations.FromString(Path(declared).read_bytes()),
        Statements.FromString(Path(statements).read_bytes()),
        diagram_.block,
        diagram_.subcell,
    )
    return layout, parameters, native


def _subcells_given(
    args: argparse.Namespace, part: part_pb2.Part | None
) -> list[placement_pb2.Subcell]:
    """The subcells that `draw` is given, their parts and cells, which its
    rows of cells place: the block's own layout's, of the directories of
    level 1's parts and of their cells (`--subcells`, `--subcell-cells`,
    `diagram.subcells`), given together, or a subcell's callees, a
    `--callee` each (`diagram.callees`), which must be those that its
    part, `part`, names."""
    if (args.subcells is None) != (args.subcell_cells is None):
        raise SystemExit(
            "stick_layout draw: give --subcells and --subcell-cells together"
        )
    subcells = (
        diagram.subcells(Path(args.subcells), Path(args.subcell_cells))
        if args.subcells is not None and args.subcell_cells is not None
        else diagram.callees(args.callee)
    )
    if part is not None and [s.part.name for s in subcells] != list(part.subcells):
        raise SystemExit(
            f"stick_layout draw: the subcell {part.name} calls "
            f"{', '.join(part.subcells) or 'none'}, whose parts and cells are given a "
            "--callee each, but those given are of "
            f"{', '.join(s.part.name for s in subcells) or 'none'}"
        )
    return subcells


def _written_alone(args: argparse.Namespace) -> None:
    """Refuses the block's own files of a subcell's drawing (`--part`),
    which writes its cells and its Drawing alone, as its placer's file
    holds it."""
    written = [
        f for f in ("gds", "drawn_circuit", "circuit") if getattr(args, f) is not None
    ]
    if written:
        raise SystemExit(
            "stick_layout draw: a subcell's drawing writes its cells and its "
            "Drawing alone, as its placer's file holds it: give no "
            + ", ".join("--" + f.replace("_", "-") for f in written)
            + " with --part"
        )


def _script(args: argparse.Namespace) -> None:
    """`draw` of a procedural layout's script, from what its host wrote,
    given its children's cells (`--child-cells`), which its rows of cells
    place, as a diagram's `draw` is; and of a script with subcells, given
    them as a diagram's derived sources are: the block's own layout its
    subcells' parts and cells (`--subcells`, `--subcell-cells`), and a
    subcell's own drawing its part (`--part`) and its callees' (`--callee`),
    which writes its cells and its Drawing alone, as a diagram's subcell's
    drawing does (`_subcell_drawn`)."""
    if args.step != "draw":
        raise SystemExit(
            f"stick_layout {args.step}: a procedural layout's host writes what "
            "this step writes of a diagram: give --diagram"
        )
    if args.choices is not None:
        raise SystemExit(
            "stick_layout draw: the choices are a stick diagram's, in its "
            "names: give no --choices with --script"
        )
    part = _part(args)
    if part is not None:
        _written_alone(args)
    declared, statements, rows, expanded, cells, drawing = _required(
        args, "declarations", "statements", "rows", "expanded", "cells", "drawing"
    )
    # The block's own files, which no subcell's drawing writes.
    files = _required(args, "gds", "drawn_circuit", "circuit") if part is None else []
    drawn = script_layout.drawn_all_from(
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
        children_of(args.child_cells),
        _subcells_given(args, part),
        part,
    )
    if part is not None:
        generate.write_cells(drawn.layout, cells, drawing)
        return
    gds, drawn_circuit, circuit = files
    generate.write(
        drawn.layout, generate.Outputs(gds, cells, drawing, drawn_circuit, circuit)
    )
    _lowering_snapshot(args, drawn.lowered)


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
    if args.part is not None and args.step == "declarations":
        raise SystemExit(
            "stick_layout declarations: the front end reads the whole diagram, "
            "and writes each subcell's part: give --part to `expand` and `draw`"
        )
    part = _part(args)
    diagram_ = diagram.Diagram(
        _diagram(args),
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
            _subcells(args),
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
            part=Path(args.part) if args.part is not None else None,
            subcells=Path(args.subcells) if args.subcells is not None else None,
            callees=[Path(callee) for callee in args.callee],
        )
    elif part is not None:
        _subcell_drawn(args, diagram_, variant, part)
    else:
        rows, expanded, gds, cells, drawing, drawn_circuit, circuit = _required(
            args,
            "rows",
            "expanded",
            "gds",
            "cells",
            "drawing",
            "drawn_circuit",
            "circuit",
        )
        layout, parameters, native = _placed(args, diagram_, variant, None)
        _same_rows(args, native, rows)
        drawn_from = expansion_pb2.Expanded.FromString(Path(expanded).read_bytes())
        lowered = diagram.draw(
            layout,
            parameters,
            native,
            drawn_from,
            diagram_,
            Declarations.FromString(Path(args.declarations).read_bytes()),
        )
        generate.write(
            layout, generate.Outputs(gds, cells, drawing, drawn_circuit, circuit)
        )
        _choices(args, layout, drawn_from, diagram_)
        _lowering_snapshot(args, lowered)


def _same_rows(args: argparse.Namespace, native: NativeRows, rows: str) -> None:
    """A RuntimeError where the rows placed again, `native`, differ from
    those that `place_rows` placed, `rows`, which the expansion read."""
    if diagram.rows_of(native) != Path(rows).read_bytes():
        raise RuntimeError(
            f"{args.block}: its rows placed again differ from those that "
            f"place_rows placed and Stick's expansion read ({rows}): the "
            "two place them through the same Rust, so this is a fault of "
            "Ledare's"
        )


def _subcell_drawn(
    args: argparse.Namespace,
    diagram_: diagram.Diagram,
    variant: diagram.Variant,
    part: part_pb2.Part,
) -> None:
    """`draw` of a subcell's derived source, of its part: its own drawing, a
    cut of the block's whole circuit (`Layout.part`), placed, lowered and
    finished as the block's is, which writes its cells and its Drawing
    alone (`generate.write_cells`), as no GDS, netlist or circuit holds a
    subcell until its placer flattens it, and its choices (`--choices`), at
    its derived source's lines under its def's name."""
    rows, expanded, cells, drawing = _required(
        args, "rows", "expanded", "cells", "drawing"
    )
    _written_alone(args)
    layout, parameters, native = _placed(args, diagram_, variant, part)
    _same_rows(args, native, rows)
    drawn_from = expansion_pb2.Expanded.FromString(Path(expanded).read_bytes())
    diagram.draw(
        layout,
        parameters,
        native,
        drawn_from,
        diagram_,
        Declarations.FromString(Path(args.declarations).read_bytes()),
    )
    generate.write_cells(layout, cells, drawing)
    _choices(args, layout, drawn_from, diagram_)


def _choices(
    args: argparse.Namespace,
    layout: Layout,
    expanded: expansion_pb2.Expanded,
    diagram_: diagram.Diagram,
) -> None:
    """Writes what the drawing's lowering chose, in the diagram's names, as
    text into `--choices`, where it is given (`diagram.chosen`)."""
    if args.choices is not None:
        Path(args.choices).write_text(
            diagram_choices.text_of(diagram.chosen(layout, expanded, diagram_))
        )


def _lowering_snapshot(args: argparse.Namespace, lowered: diagram.DrawnGraph) -> None:
    """Writes the lowering's `Drawn` message (`--drawn`) and its lowered
    `Rows` (`--lowered-rows`), where either is given, for viewers such as
    `layout_view` without rerunning the lowering."""
    if args.drawn is not None and lowered.drawn is not None:
        Path(args.drawn).write_bytes(
            lowering_messages.message_of(lowered.drawn).SerializeToString(
                deterministic=True
            )
        )
    if args.lowered_rows is not None and lowered.native is not None:
        Path(args.lowered_rows).write_bytes(diagram.rows_of(lowered.native))


def main(argv: Sequence[str]) -> int:
    args = _parser().parse_args(argv)
    try:
        run(args)
    except (LayoutError, ConstraintError, ValueError) as error:
        kind = "procedural layout" if args.script is not None else "stick diagram"
        part = _part(args)
        name = Path(args.script) if args.script is not None else _diagram(args)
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
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
