"""The sign-off tests' own stick diagrams (testdata/*.stk), and the cells
of their fixtures that no diagram draws, for tests that draw no layout
through Python's `Layout` (proposals/layout_in_rust.md, "Decided" 5).

A diagram is drawn in a test's process as a tool draws a block's diagram
(`diagram.DiagramLayout`, `layout`, `of_block`), or found by the reference
that a tool reads (`reference`); or, of rows alone, its rows are placed as
the drawing step places them (`rows`), for a fixture that writes its wires
and pins into the layout's cell and finishes it, as it breaks a rule on
purpose or pins a transistor's own contact. A passive device's cell is the
PDK's device library's drawing of it (`devices`), and a cell is extended
in its message, with shapes, pins and children placed (`with_shapes`).

The diagrams, their parameters' descriptor set and Stick's programs are this
library's data, found in the runfiles by their paths, so that a test that
depends on a fixture is given nothing more."""

from __future__ import annotations

import tempfile
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.layout import cell_pb2, connectivity
from ledare.layout import layout as layout_module
from ledare.layout.cell import Cell, OpenLayersStatement, Shape, from_library
from ledare.layout.child_cells import ChildCells
from ledare.layout.devices import passives, primitives
from ledare.layout.geometry import Rect, Transform
from ledare.layout.layout import Layout, NativeRows
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.statements import Stated
from ledare.layout.statements_pb2 import Statements
from ledare.layout.stick import diagram
from ledare.layout.tech import Tech
from ledare.parameters_pb2 import NoParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block, Generator

# The package, which the diagrams' labels name, and its files' place in the
# runfiles.
PACKAGE = "//ledare/signoff"
_RUNFILES = "_main/ledare/signoff"
# Stick's programs' place in the runfiles.
_STICK = "_main/ledare/layout/stick"

# The PDKs that the diagrams are typed on.
PDKS = ("gf180mcuD", "sky130A")


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _programs() -> diagram.Programs:
    """Stick's programs, as the build gives a block's drawing step them."""
    return diagram.Programs(
        _runfile(f"{_STICK}/expansion/stick_declarations"),
        _runfile(f"{_STICK}/expansion/stick_expand"),
        _runfile(f"{_STICK}/frontend/pdk_descriptors.binpb"),
    )


def stick(name: str, path: Path | None = None) -> diagram.Diagram:
    """The diagram `name`, a file of testdata, or the file at `path`, as
    `DiagramLayout` reads it."""
    return diagram.Diagram(
        path or _runfile(f"{_RUNFILES}/testdata/{name}"),
        _runfile(f"{_RUNFILES}/diagrams_descriptors.binpb"),
        PDKS,
        f"{PACKAGE}:{name.removesuffix('.stk')}",
    )


def reference(generator: str, name: str, located: bool = False) -> str:
    """The reference to the layout of `generator`, a schematic generator's
    "module:function", drawn from the diagram `name`, as the build writes a
    block's (`DiagramLayout.of`), each file by its rlocation path, for a
    tool that finds a block's layout by its reference, as the sweep does;
    `located`, each by its path in the runfiles, for a program that reads
    the paths as they are, as a check's program does."""
    fields = {
        "generator": generator,
        "block": f"{PACKAGE}:{name.removesuffix('.stk')}",
        "diagram": f"{_RUNFILES}/testdata/{name}",
        "descriptors": f"{_RUNFILES}/diagrams_descriptors.binpb",
        "pdks": ",".join(PDKS),
        "declarations": f"{_STICK}/expansion/stick_declarations",
        "expand": f"{_STICK}/expansion/stick_expand",
        "pdk_descriptors": f"{_STICK}/frontend/pdk_descriptors.binpb",
        "subcell_depth": "1",
    }
    if located:
        for key in (
            "diagram",
            "descriptors",
            "declarations",
            "expand",
            "pdk_descriptors",
        ):
            fields[key] = str(_runfile(fields[key]))
    return diagram.PREFIX + ";".join(f"{k}={v}" for k, v in fields.items())


def layout(schematic: Generator[Any], name: str) -> diagram.DiagramLayout:
    """The layout of `schematic` drawn from the diagram `name`."""
    return diagram.DiagramLayout(schematic, stick(name), _programs())


def drawn(
    schematic: Generator[Any],
    name: str,
    parameters: Message,
    pdk: Pdk,
    children: ChildCells | None = None,
) -> Layout:
    """`schematic` at `parameters` on `pdk` drawn from the diagram `name`
    and finished, as the drawing step draws it, given `children`, the cells
    of the blocks that it places."""
    return layout(schematic, name).draw(parameters, pdk, children)


def frame_of(*rows: str, statements: Sequence[str] = ()) -> str:
    """A diagram of rows alone, one frame of `rows`, each a row's or a
    rail's binding as a diagram writes it (`nmos := row("MN", sd = "down")`,
    `vss := rail("vss", contact_rows = 2)`), from the top down, with every
    row's ends, and the layout's `statements` (`exact_gap(nring, n, 2000)`):
    for a test that writes the rows that it varies (`rows`'s `text`)."""
    names = ", ".join(row.split(":=")[0].strip() for row in rows)
    listed = "".join(f"                {row},\n" for row in rows)
    stated = "".join(f"        {statement},\n" for statement in statements)
    return (
        "layout(\n    frames = [\n        frame(\n            columns = [\n"
        f"                left_end({names}),\n                right_end({names}),\n"
        f"            ],\n            rows = [\n{listed}            ],\n"
        "        ),\n    ],\n"
        + (f"    statements = [\n{stated}    ],\n" if statements else "")
        + ")\n"
    )


def rows(
    block: Block,
    name: str,
    pdk: Pdk,
    text: str | None = None,
    stated: Sequence[Stated] = (),
) -> tuple[Layout, NativeRows]:
    """The rows that the diagram `name`, of rows alone, declares for
    `block` on `pdk`, placed on a layout of the block as the drawing step
    places them (`diagram.place`), with the statements that they draw by:
    nothing routed or finished. Given `text`, the diagram is that text,
    named `name`, which a test writes of the rows that it varies, rather
    than a file of testdata; `stated` are stated on the layout before the
    rows are placed, as a block's parameters state what no diagram states
    (`no_matched_enclosures`). For a test of the rows as placed, which
    freezes the cell, or a fixture that draws what no diagram states, its
    wires by the rows' terminals, which it writes into the layout's cell
    (`Cell.add`, `Cell.pin`), as a rule broken on purpose or a pin on a
    transistor's own contact, before it finishes it (`Layout.finish`),
    which checks it as it checks every drawn cell."""
    programs = _programs()
    parameters = NoParameters()
    layout_ = Layout(block, pdk)
    layout_.state(*stated)
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        path = None
        if text is not None:
            path = work / name
            path.write_text(text)
        written = stick(name, path)
        variant = diagram.variant_files(block, pdk, parameters, work, block.name)
        declared_path = work / "declarations.binpb"
        statements_path = work / "statements.binpb"
        diagram.declarations(programs, written, variant, declared_path, statements_path)
        declared = Declarations.FromString(declared_path.read_bytes())
        statements = Statements.FromString(statements_path.read_bytes())
    native = diagram.place(layout_, parameters, declared, statements, written.block)
    return layout_, native


def of_block(
    block: Block, name: str, pdk: Pdk, children: ChildCells | None = None
) -> Layout:
    """`block`, a schematic that a fixture built from the PDK's figures,
    drawn on `pdk` from the diagram `name` and finished, given `children`:
    the block as a generator of no parameters, as a tool draws a block's
    diagram at its parameters."""
    schematic = Generator(block.name, NoParameters, lambda _p, _pdk: block)
    return drawn(schematic, name, NoParameters(), pdk, children)


@dataclass(frozen=True)
class Placed:
    """A finished cell placed in another as instance `name`, moved by
    (`x`, `y`)."""

    name: str
    cell: Cell
    x: int = 0
    y: int = 0


def with_shapes(
    cell: Cell,
    pdk: str,
    shapes: Iterable[Shape] = (),
    pins: Iterable[Shape] = (),
    placed: Iterable[Placed] = (),
    name: str | None = None,
) -> Cell:
    """`cell`, a finished cell, with `shapes`, the pins `pins` and the
    cells `placed` written into its top cell's message, after what its
    drawing drew: a fixture's shapes that no diagram states, as one that
    breaks a rule on purpose, and its children placed where it puts them;
    named `name`, its module's, where given, for a cell drawn of a part of
    the module. The cell is read back from the message, as a check reads a
    block's cells (`from_library`)."""
    library = cell.library(pdk)
    (top,) = [c for c in library.cells if c.name == library.top]
    if name is not None:
        top.name = name
        library.top = name
    known = {c.name for c in library.cells}
    for child in placed:
        drawn = child.cell.library(pdk)
        library.cells.extend(c for c in drawn.cells if c.name not in known)
        known |= {c.name for c in drawn.cells}
        top.geometry.placements.add(
            name=child.name, cell=drawn.top, x=child.x, y=child.y
        )
    for shape in shapes:
        top.geometry.shapes.add(
            layer=shape.layer,
            net=shape.net,
            rect=shape.rect.proto(),
            source=shape.source,
        )
    for pin in pins:
        top.geometry.pins.add(layer=pin.layer, net=pin.net, rect=pin.rect.proto())
    return from_library(library)


def devices(
    name: str,
    drawing: passives.Drawing,
    transform: Transform = Transform(),
    pins: Mapping[tuple[str, str], str] | None = None,
    open_layers: OpenLayersStatement | None = None,
) -> Cell:
    """A cell `name` of a device drawing's shapes alone, as the PDK's
    device library draws them (`passives`), placed by `transform`, each a
    shape that the drawing generated, with a pin of a net on each of its
    terminals that `pins` names, by device and terminal, leaving
    `open_layers` open; finished. For a fixture whose check reads the
    device as drawn, as the decks and LVS do, which no diagram draws or
    which it draws alone."""
    cell = Cell(name)
    if open_layers is not None:
        cell.open_layers.append(open_layers)
    for shape in drawing.shapes:
        moved = shape.transformed(transform)
        cell.add(moved.layer, moved.rect, moved.net, cell_pb2.Shape.GENERATED)
    for (device, terminal), net in (pins or {}).items():
        (found,) = {
            t.shape.transformed(transform)
            for t in drawing.terminals
            if (t.device, t.name) == (device, terminal)
        }
        cell.pin(net, found.layer, found.rect)
    cell.freeze()
    return cell


class Unconnected(ValueError):
    """A fixture's cell, completed after or without `Layout.finish`, that
    `finish` would refuse for its connectivity."""


def connected(cell: Cell, block: Block, pdk: Pdk) -> Cell:
    """`cell`, the layout of `block` on `pdk`, completed after its drawing
    finished or with no drawing to finish it, as a fixture writes shapes
    into a cell's message or a cell of its own: checked as `Layout.finish`
    checks a cell's connectivity, its children's shapes among it, each net
    named as the cell names it (`connectivity.check`'s shorts, opens and
    unconnected cuts, `floating`'s conductors that reach no terminal or
    pin, and `notches`), so that a fixture that drew an open fails its own
    construction, as one that `finish` drew would. An `Unconnected` naming
    each problem where it finds any."""
    flat = list(layout_module._flattened(cell, block, "", {}))
    shapes = [s for s in flat if isinstance(s, Shape)]
    placed = [p for p in flat if isinstance(p, connectivity.PlacedPin)]
    tech = Tech(pdk)
    problems = [p.message for p in connectivity.check(shapes, tech)]
    problems += [
        p.message for p in connectivity.floating(shapes, tech, cell.pins, placed)
    ]
    problems += [p.message for p in connectivity.notches(shapes, tech)]
    if problems:
        raise Unconnected(f"{cell.name}: " + "; ".join(problems))
    return cell


def add(layout: Layout, shapes: Iterable[Shape]) -> None:
    """Writes `shapes` into `layout`'s cell, as the fixture draws them."""
    for shape in shapes:
        layout.cell.add(shape.layer, shape.rect, shape.net, shape.source)


def wire(tech: Tech, net: str, layer: str, *points: tuple[int, int]) -> list[Shape]:
    """A wire of `net` on `layer` through `points`, each step horizontal or
    vertical, at the layer's least width, rounded up to an even number of
    grid steps so that it is centred on the points, reaching half its width
    past its ends: each step a rectangle that the drawing generated."""
    wide = -(-tech.width(layer) // (2 * tech.grid)) * 2 * tech.grid
    half = wide // 2
    return [
        Shape(
            layer,
            Rect(
                min(x0, x1) - half,
                min(y0, y1) - half,
                max(x0, x1) + half,
                max(y0, y1) + half,
            ),
            net,
            cell_pb2.Shape.GENERATED,
        )
        for (x0, y0), (x1, y1) in zip(points, points[1:])
    ]


def via(
    tech: Tech,
    net: str,
    x: int,
    y: int,
    bottom: str,
    top: str,
    horizontal: dict[str, bool] | None = None,
    landed: tuple[str, ...] = (),
) -> list[Shape]:
    """A stack of single cuts at (x, y) from `bottom` up to `top`, with
    their pads, as the PDK's rules draw it (`primitives.via`): pads on the
    conductors in `landed` are on wires of the net, which hold their area;
    `horizontal` says, by conductor, whether a pad's long side runs along
    x."""
    return [
        Shape(s.layer, s.rect, s.net, cell_pb2.Shape.GENERATED)
        for s in primitives.via(tech, bottom, top, x, y, net, horizontal, landed)
    ]
