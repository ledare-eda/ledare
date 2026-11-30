# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Rows placed and finished by Stick's and the drawing program's Rust binaries
(`stick_declarations`, `place_rows`, `draw --placed`, `finish_placed`), for
sign-off fixtures that edit placed drawings with hand-drawn shapes, pins,
statements or child cells before finishing without Python's `Layout`
(proposals/done/layout_in_rust.md, step 17)."""

from __future__ import annotations

import subprocess
import tempfile
from collections.abc import Iterable, Sequence
from dataclasses import dataclass, field
from pathlib import Path

from python.runfiles import runfiles

from ledare import parameters_pb2
from ledare import runfiles as ledare_runfiles
from ledare.circuit import net_images
from ledare.layout import cell_pb2, statements_pb2
from ledare.layout.cell import Cell, Shape, from_library
from ledare.layout.devices import primitives
from ledare.layout.draw import placed_pb2 as draw_placed_pb2
from ledare.layout.geometry import Rect, Transform
from ledare.layout.tech import Tech
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block

PACKAGE = "//ledare/signoff"
_RUNFILES = ledare_runfiles.own_path("ledare/signoff")
_STICK = ledare_runfiles.own_path("ledare/layout/stick")
_PLACE_ROWS = ledare_runfiles.own_path("ledare/layout/rows/place_rows")
_DRAW = ledare_runfiles.own_path("ledare/layout/draw/draw")
_FINISH_PLACED = ledare_runfiles.own_path("ledare/layout/draw/finish_placed")

# The PDKs that the sign-off diagrams are typed on.
PDKS = ("gf180mcuD", "sky130A")


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _run(command: Sequence[str], step: str) -> None:
    ran = subprocess.run(command, capture_output=True, text=True, check=False)
    if ran.returncode != 0:
        output = (ran.stderr or ran.stdout).strip()
        raise RuntimeError(f"{step} exited {ran.returncode}: {output}")


def _rect(rect: cell_pb2.Rect) -> Rect:
    return Rect(rect.x0, rect.y0, rect.x1, rect.y1)


def _shape(shape: cell_pb2.Shape) -> Shape:
    return Shape(shape.layer, _rect(shape.rect), shape.net, shape.source)


def frame_of(*rows: str, statements: Sequence[str] = ()) -> str:
    """A diagram of rows alone, one frame of `rows`, from the top down, with
    every row's ends, and optional layout `statements`."""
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


def wire(tech: Tech, net: str, layer: str, *points: tuple[int, int]) -> list[Shape]:
    """A wire of `net` on `layer` through `points`, each step horizontal or
    vertical, at the layer's least width rounded up to an even number of grid
    steps, reaching half its width past its ends (`GENERATED`)."""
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
    """A stack of single cuts at `(x, y)` from `bottom` up to `top`, with
    their pads (`primitives.via`, `GENERATED`)."""
    return [
        Shape(s.layer, s.rect, s.net, cell_pb2.Shape.GENERATED)
        for s in primitives.via(tech, bottom, top, x, y, net, horizontal, landed)
    ]


@dataclass(frozen=True)
class PlacedRow:
    """One row as placed by the rows' program: its name, active box, and
    envelope."""

    name: str
    active: Rect
    envelope: Rect


@dataclass
class PlacedChild:
    """A child cell placement in a `PlacedDrawing` whose transform can be
    adjusted before finishing."""

    cell: Cell
    _proto: cell_pb2.Placement

    @property
    def transform(self) -> Transform:
        return Transform(
            self._proto.x, self._proto.y, self._proto.rotation, self._proto.mirror
        )

    def move(self, dx: int, dy: int) -> PlacedChild:
        self._proto.x += dx
        self._proto.y += dy
        return self


@dataclass
class PlacedDrawing:
    """An editable `ledare.draw.Placed` drawing backed by `finish_placed`:
    carries the placed rows' view (where rows were placed), accepts hand-drawn
    shapes, pins, open-layer statements and child placements, and finishes
    through the Rust `finish_placed` binary."""

    block: Block
    pdk: Pdk
    tech: Tech
    placed: draw_placed_pb2.Placed
    declarations: bytes | None = None
    rows: tuple[PlacedRow, ...] = ()
    pins: dict[str, Shape] = field(default_factory=dict)
    shapes: tuple[Shape, ...] = ()
    _children: list[Cell] = field(default_factory=list)

    @property
    def bbox(self) -> Rect:
        return Rect.bounding(s.rect for s in self.shapes)

    def cell_shapes(self) -> list[Shape]:
        """Current shapes in the editable cell geometry."""
        return [_shape(s) for s in self.placed.cell.shapes]

    def add(
        self,
        layer: str,
        rect: Rect,
        net: str = "",
        source: int = cell_pb2.Shape.BLOCK,
    ) -> None:
        self.placed.cell.shapes.add(
            layer=layer,
            net=net,
            rect=rect.proto(),
            source=source,
        )

    def add_shapes(self, shapes: Iterable[Shape]) -> None:
        for shape in shapes:
            self.add(shape.layer, shape.rect, shape.net, shape.source)

    def pin(self, net: str, layer: str, rect: Rect) -> None:
        self.placed.cell.pins.add(net=net, layer=layer, rect=rect.proto())

    def drawn(self, device: str, count: int = 1) -> None:
        """Records `count` units drawn for `device` (such as a passive device
        whose shapes were added directly to the cell before finishing)."""
        self.placed.drawn.add(name=device, count=count)

    def leave_open(self, *layers: str, why: str) -> None:
        """States `layers` left open for `why`; `finish_placed` validates,
        closes over fill marks, and orders them via
        `draw_lowering::applied::open_layers`."""
        self.placed.cell.open_layers.add(layers=layers, why=why)

    def place(self, name: str, child: Cell) -> PlacedChild:
        proto = self.placed.cell.placements.add(name=name, cell=child.name)
        self._children.append(child)
        return PlacedChild(cell=child, _proto=proto)

    def finish(self) -> Cell:
        """Finishes the edited `Placed` drawing via `finish_placed` and
        returns the finished `Cell`."""
        finish_bin = _runfile(_FINISH_PLACED)
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            placed_path = work / "placed.binpb"
            placed_path.write_bytes(self.placed.SerializeToString(deterministic=True))
            circuit_path = work / "circuit.binpb"
            circuit_path.write_bytes(
                self.block.package.SerializeToString(deterministic=True)
            )
            descriptor_path = work / "descriptor.binpb"
            descriptor_path.write_bytes(
                self.pdk.descriptor.SerializeToString(deterministic=True)
            )
            cells_path = work / "cells.binpb"

            cmd = [
                str(finish_bin),
                f"--placed={placed_path}",
                f"--circuit-in={circuit_path}",
                f"--pdk-descriptor={descriptor_path}",
                f"--cells={cells_path}",
            ]
            if self.declarations is not None:
                decl_path = work / "declarations.binpb"
                decl_path.write_bytes(self.declarations)
                cmd.append(f"--declarations={decl_path}")

            seen: set[int] = set()
            for index, child in enumerate(self._children):
                if id(child) in seen:
                    continue
                seen.add(id(child))
                child_path = work / f"child_{index}.cells.binpb"
                child_path.write_bytes(
                    child.library(self.pdk.name).SerializeToString(deterministic=True)
                )
                cmd.append(f"--child-cells={child.name}|{child_path}")

            _run(cmd, f"finish_placed on {self.block.name}")
            library = cell_pb2.Library.FromString(cells_path.read_bytes())
        return from_library(library)


def empty(block: Block, pdk: Pdk) -> PlacedDrawing:
    """An empty rowless `PlacedDrawing` for a block with no native rows
    (such as a parent placing child cells)."""
    return PlacedDrawing(
        block=block,
        pdk=pdk,
        tech=Tech(pdk),
        placed=draw_placed_pb2.Placed(),
    )


def connected(cell: Cell, block: Block, pdk: Pdk) -> Cell:
    """Checks `cell`'s connectivity against `block` on `pdk` via
    `finish_placed --connectivity` (Rust `connectivity::check`, `floating`,
    `notch_sites` and placed blocks' outside-tied n-wells) without modifying
    `cell`, and returns `cell` unchanged."""
    finish_bin = _runfile(_FINISH_PLACED)
    placed = draw_placed_pb2.Placed(cell=cell.proto().geometry)
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        if cell.instances and "|" in str(work):
            raise ValueError(
                f"{work}: temporary directory path contains `|`, which `finish_placed` "
                "uses to split `--child-cells=<target>|<path>`"
            )
        placed_path = work / "placed.binpb"
        placed_path.write_bytes(placed.SerializeToString(deterministic=True))
        circuit_path = work / "circuit.binpb"
        circuit_path.write_bytes(block.package.SerializeToString(deterministic=True))
        descriptor_path = work / "descriptor.binpb"
        descriptor_path.write_bytes(
            pdk.descriptor.SerializeToString(deterministic=True)
        )
        cmd = [
            str(finish_bin),
            f"--placed={placed_path}",
            f"--circuit-in={circuit_path}",
            f"--pdk-descriptor={descriptor_path}",
            "--connectivity",
        ]
        seen: set[int] = set()
        for index, instance in enumerate(cell.instances):
            child = instance.cell
            if id(child) in seen:
                continue
            seen.add(id(child))
            child_path = work / f"child_{index}.cells.binpb"
            child_path.write_bytes(
                child.library(pdk.name).SerializeToString(deterministic=True)
            )
            cmd.append(f"--child-cells={child.name}|{child_path}")
        _run(cmd, f"finish_placed --connectivity on {cell.name}")
    return cell


def rows(
    block: Block,
    name: str,
    pdk: Pdk,
    text: str | None = None,
    no_matched_enclosures: Sequence[parameters_pb2.NoMatchedEnclosures] = (),
) -> PlacedDrawing:
    """Places the rows declared by the stick diagram `name` (read from
    `testdata/<name>` when `text` is None) for `block` on `pdk`, running
    `stick_declarations`, `place_rows`, and `draw --placed`."""
    if text is None:
        text = _runfile(f"{_RUNFILES}/testdata/{name}").read_text()
    declarations_bin = _runfile(f"{_STICK}/expansion/stick_declarations")
    place_rows_bin = _runfile(_PLACE_ROWS)
    draw_bin = _runfile(_DRAW)
    descriptors = _runfile(f"{_RUNFILES}/diagrams_descriptors.binpb")
    pdk_descriptors = _runfile(f"{_STICK}/frontend/pdk_descriptors.binpb")
    variant_name = name.removesuffix(".stk")
    label = f"{PACKAGE}:{variant_name}"
    assert parameters_pb2.NoParameters.DESCRIPTOR is not None
    message = parameters_pb2.NoParameters.DESCRIPTOR.full_name
    pdks_arg = ",".join(PDKS)

    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        diagram_path = work / name
        diagram_path.write_text(text)
        parameters_path = work / "parameters.binpb"
        parameters_path.write_bytes(
            parameters_pb2.NoParameters().SerializeToString(deterministic=True)
        )
        parameters_text = work / "parameters.txtpb"
        parameters_text.write_text(f"# proto-message: {message}\n")
        circuit_path = work / "circuit.binpb"
        circuit_path.write_bytes(block.package.SerializeToString(deterministic=True))
        images_path = work / "images.binpb"
        images_path.write_bytes(
            net_images.images(block.package, block.module.name).SerializeToString(
                deterministic=True
            )
        )
        descriptor_path = work / "descriptor.binpb"
        descriptor_path.write_bytes(
            pdk.descriptor.SerializeToString(deterministic=True)
        )
        declared_path = work / "declarations.binpb"
        statements_path = work / "statements.binpb"
        rows_path = work / "rows.binpb"
        placed_path = work / "placed.binpb"

        variant_flag = "--variant=" + ":".join(
            [
                block.name,
                pdk.name,
                str(parameters_path),
                str(circuit_path),
                str(images_path),
                str(descriptor_path),
            ]
        )
        _run(
            [
                str(declarations_bin),
                f"--diagram={diagram_path}",
                f"--descriptors={descriptors}",
                f"--message={message}",
                f"--pdks={pdks_arg}",
                f"--pdk-descriptors={pdk_descriptors}",
                variant_flag,
                f"--output={declared_path}",
                f"--statements={statements_path}",
                "--subcell-depth=1",
            ],
            f"stick_declarations on {name}",
        )
        if no_matched_enclosures:
            stated = statements_pb2.Statements.FromString(statements_path.read_bytes())
            for declined in no_matched_enclosures:
                stmt = stated.statements.add()
                stmt.no_matched_enclosures.CopyFrom(declined)
            statements_path.write_bytes(stated.SerializeToString(deterministic=True))
        _run(
            [
                str(place_rows_bin),
                f"--block={label}",
                f"--pdk={pdk.name}",
                f"--diagram={diagram_path}",
                f"--descriptors={descriptors}",
                f"--parameters-text={parameters_text}",
                f"--parameters={parameters_path}",
                f"--circuit={circuit_path}",
                f"--pdk-descriptor={descriptor_path}",
                f"--declarations={declared_path}",
                f"--statements={statements_path}",
                f"--output={rows_path}",
            ],
            f"place_rows on {name}",
        )
        _run(
            [
                str(draw_bin),
                "draw",
                f"--block={label}",
                f"--variant={variant_name}",
                f"--pdk={pdk.name}",
                f"--diagram={diagram_path}",
                f"--descriptors={descriptors}",
                f"--pdks={pdks_arg}",
                f"--pdk-descriptors={pdk_descriptors}",
                f"--parameters-text={parameters_text}",
                f"--parameters={parameters_path}",
                f"--circuit-in={circuit_path}",
                f"--images={images_path}",
                f"--pdk-descriptor={descriptor_path}",
                f"--declarations={declared_path}",
                f"--statements={statements_path}",
                f"--rows={rows_path}",
                f"--expanded={work / 'unused_expanded.binpb'}",
                f"--gds={work / 'unused.gds'}",
                f"--cells={work / 'unused_cells.binpb'}",
                f"--drawing={work / 'unused_drawing.binpb'}",
                f"--drawn-circuit={work / 'unused_drawn.binpb'}",
                f"--circuit={work / 'unused_circuit.binpb'}",
                f"--placed={placed_path}",
            ],
            f"draw --placed on {name}",
        )
        declarations_bytes = declared_path.read_bytes()
        drawn_placed = draw_placed_pb2.Placed.FromString(placed_path.read_bytes())

    rows_placed = drawn_placed.rows
    placed_rows = tuple(
        PlacedRow(row.name, _rect(extra.active), _rect(row.envelope))
        for row, extra in zip(
            rows_placed.rows.rows, rows_placed.placed_rows, strict=True
        )
    )
    pins = {
        p.name: Shape(p.shape.layer, _rect(p.shape.rect), p.shape.net)
        for p in rows_placed.rows.pins
    }
    shapes = tuple(
        Shape(s.layer, _rect(s.rect), s.net) for s in rows_placed.rows.shapes
    )
    return PlacedDrawing(
        block=block,
        pdk=pdk,
        tech=Tech(pdk),
        placed=drawn_placed,
        declarations=declarations_bytes,
        rows=placed_rows,
        pins=pins,
        shapes=shapes,
    )
