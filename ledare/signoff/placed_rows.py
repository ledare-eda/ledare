"""Rows and finished sign-off test diagrams run through Stick's and the
drawing program's Rust binaries (`stick_declarations`, `place_rows`,
`stick_expand`, `draw`, `finish_placed`), for sign-off fixtures and tests that
read placed rows or draw testdata diagrams without Python's `Layout`
(proposals/layout_in_rust.md, step 17).

The programs and their descriptor sets are this library's data, found in the
runfiles by their paths, so that a fixture generator or test that uses it
carries neither Python's `Layout` nor the rows' Python placement binding."""

from __future__ import annotations

import subprocess
import tempfile
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from ledare import schematic_circuit
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.cell import (
    Cell,
    GuardRingStatement,
    Shape,
    TapRowRecord,
    TransistorRowRecord,
    from_library,
)
from ledare.layout.draw import placed_pb2 as draw_placed_pb2
from ledare.layout.geometry import Rect
from ledare.parameters_pb2 import NoParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block

PACKAGE = "//ledare/signoff"
_RUNFILES = "_main/ledare/signoff"
_STICK = "_main/ledare/layout/stick"
_PLACE_ROWS = "_main/ledare/layout/rows/place_rows"
_DRAW = "_main/ledare/layout/draw/draw"
_FINISH_PLACED = "_main/ledare/layout/draw/finish_placed"

# The PDKs that the sign-off diagrams are typed on.
PDKS = ("gf180mcuD", "sky130A")


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def frame_of(*rows: str, statements: Sequence[str] = ()) -> str:
    """A diagram of rows alone, one frame of `rows`, each a row's or a
    rail's binding as a diagram writes it (`nmos := row("MN", sd = "down")`,
    `vss := rail("vss", contact_rows = 2)`), from the top down, with every
    row's ends, and the layout's `statements` (`exact_gap(nring, n, 2000)`)."""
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


@dataclass(frozen=True)
class PlacedRow:
    """One row as placed by the rows' program: its name, its active box and
    its envelope."""

    name: str
    active: Rect
    envelope: Rect


@dataclass(frozen=True)
class PlacedRows:
    """The rows of a diagram of rows alone as placed by the drawing program:
    an unfrozen cell holding their generated shapes, each row's boxes, each
    row-owned shape's owner, the records that `finish` writes of the rows
    and rings (read from `finish_placed --records`), and the dummies that
    the rows drew."""

    cell: Cell
    rows: tuple[PlacedRow, ...]
    owners: Mapping[Shape, str]
    guard_rings: list[GuardRingStatement]
    tap_rows: list[TapRowRecord]
    transistor_rows: list[TransistorRowRecord]
    dummies: tuple[circuit_pb2.Mosfet, ...]


@dataclass(frozen=True)
class _Prepared:
    diagram: Path
    descriptors: Path
    pdk_descriptors: Path
    parameters: Path
    parameters_text: Path
    circuit: Path
    images: Path
    descriptor: Path
    declared: Path
    statements: Path
    rows: Path
    label: str
    message: str
    pdks_arg: str
    variant_flag: str


def _rect(rect: cell_pb2.Rect) -> Rect:
    return Rect(rect.x0, rect.y0, rect.x1, rect.y1)


def _run(command: Sequence[str], step: str) -> None:
    ran = subprocess.run(command, capture_output=True, text=True, check=False)
    if ran.returncode != 0:
        output = (ran.stderr or ran.stdout).strip()
        raise RuntimeError(f"{step} exited {ran.returncode}: {output}")


def _prepare(
    work: Path, block: Block, name: str, pdk: Pdk, diagram_path: Path
) -> _Prepared:
    """Writes variant inputs and runs `stick_declarations` and `place_rows`."""
    declarations_bin = _runfile(f"{_STICK}/expansion/stick_declarations")
    place_rows_bin = _runfile(_PLACE_ROWS)
    descriptors = _runfile(f"{_RUNFILES}/diagrams_descriptors.binpb")
    pdk_descriptors = _runfile(f"{_STICK}/frontend/pdk_descriptors.binpb")
    label = f"{PACKAGE}:{name.removesuffix('.stk')}"
    assert NoParameters.DESCRIPTOR is not None
    message = NoParameters.DESCRIPTOR.full_name
    pdks_arg = ",".join(PDKS)

    parameters_path = work / "parameters.binpb"
    parameters_path.write_bytes(NoParameters().SerializeToString(deterministic=True))
    parameters_text = work / "parameters.txtpb"
    parameters_text.write_text(f"# proto-message: {message}\n")
    circuit_path = work / "circuit.binpb"
    circuit_path.write_bytes(block.package.SerializeToString(deterministic=True))
    images_path = work / "images.binpb"
    images_path.write_bytes(
        schematic_circuit.images(block.package, block.module.name).SerializeToString(
            deterministic=True
        )
    )
    descriptor_path = work / "descriptor.binpb"
    descriptor_path.write_bytes(pdk.descriptor.SerializeToString(deterministic=True))
    declared_path = work / "declarations.binpb"
    statements_path = work / "statements.binpb"
    rows_path = work / "rows.binpb"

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
    return _Prepared(
        diagram=diagram_path,
        descriptors=descriptors,
        pdk_descriptors=pdk_descriptors,
        parameters=parameters_path,
        parameters_text=parameters_text,
        circuit=circuit_path,
        images=images_path,
        descriptor=descriptor_path,
        declared=declared_path,
        statements=statements_path,
        rows=rows_path,
        label=label,
        message=message,
        pdks_arg=pdks_arg,
        variant_flag=variant_flag,
    )


def rows(block: Block, name: str, pdk: Pdk, text: str) -> PlacedRows:
    """Places the rows declared by the stick diagram `text` (named `name`)
    for `block` on `pdk`, running `stick_declarations`, `place_rows`,
    `draw --placed` and `finish_placed --records`."""
    draw_bin = _runfile(_DRAW)
    finish_placed_bin = _runfile(_FINISH_PLACED)
    variant_name = name.removesuffix(".stk")

    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        diagram_path = work / name
        diagram_path.write_text(text)
        prep = _prepare(work, block, name, pdk, diagram_path)
        placed_path = work / "placed.binpb"
        records_path = work / "records.binpb"

        _run(
            [
                str(draw_bin),
                "draw",
                f"--block={prep.label}",
                f"--variant={variant_name}",
                f"--pdk={pdk.name}",
                f"--diagram={prep.diagram}",
                f"--descriptors={prep.descriptors}",
                f"--pdks={prep.pdks_arg}",
                f"--pdk-descriptors={prep.pdk_descriptors}",
                f"--parameters-text={prep.parameters_text}",
                f"--parameters={prep.parameters}",
                f"--circuit-in={prep.circuit}",
                f"--images={prep.images}",
                f"--pdk-descriptor={prep.descriptor}",
                f"--declarations={prep.declared}",
                f"--statements={prep.statements}",
                f"--rows={prep.rows}",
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
        _run(
            [
                str(finish_placed_bin),
                f"--placed={placed_path}",
                f"--declarations={prep.declared}",
                f"--circuit-in={prep.circuit}",
                f"--pdk-descriptor={prep.descriptor}",
                f"--records={records_path}",
            ],
            f"finish_placed --records on {name}",
        )
        drawn_placed = draw_placed_pb2.Placed.FromString(placed_path.read_bytes())
        records = cell_pb2.Geometry.FromString(records_path.read_bytes())

    rows_placed = drawn_placed.rows
    cell = Cell(block.name)
    for shape in drawn_placed.cell.shapes:
        cell.add(shape.layer, _rect(shape.rect), shape.net, shape.source)
    parsed = from_library(
        cell_pb2.Library(
            cells=[cell_pb2.Cell(name=block.name, geometry=records)],
            top=block.name,
            pdk=pdk.name,
        )
    )
    # Row shapes for `owners` carry default source (BLOCK), matching
    # `NativeRows.owners` (`rows/native.py`'s `_shape`).
    row_shapes = tuple(
        Shape(s.layer, _rect(s.rect), s.net) for s in rows_placed.rows.shapes
    )
    owners = {row_shapes[o.shape]: o.row for o in rows_placed.rows.owners}
    placed_rows = tuple(
        PlacedRow(row.name, _rect(extra.active), _rect(row.envelope))
        for row, extra in zip(
            rows_placed.rows.rows, rows_placed.placed_rows, strict=True
        )
    )
    return PlacedRows(
        cell=cell,
        rows=placed_rows,
        owners=owners,
        guard_rings=list(parsed.guard_rings),
        tap_rows=list(parsed.tap_rows),
        transistor_rows=list(parsed.transistor_rows),
        dummies=tuple(rows_placed.dummies),
    )


def of_block(block: Block, name: str, pdk: Pdk) -> Cell:
    """Draws `block` on `pdk` from the sign-off testdata diagram `name` and
    finishes it through the Rust pipeline (`stick_declarations`, `place_rows`,
    `stick_expand`, `draw`), without loading Python's `Layout`."""
    expand_bin = _runfile(f"{_STICK}/expansion/stick_expand")
    draw_bin = _runfile(_DRAW)
    diagram_path = _runfile(f"{_RUNFILES}/testdata/{name}")

    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        prep = _prepare(work, block, name, pdk, diagram_path)
        expanded_path = work / "expanded.binpb"
        cells_path = work / "cells.binpb"

        _run(
            [
                str(expand_bin),
                f"--diagram={prep.diagram}",
                f"--descriptors={prep.descriptors}",
                f"--message={prep.message}",
                f"--pdks={prep.pdks_arg}",
                f"--pdk-descriptors={prep.pdk_descriptors}",
                prep.variant_flag,
                f"--rows={prep.rows}",
                f"--output={expanded_path}",
            ],
            f"stick_expand on {name}",
        )
        _run(
            [
                str(draw_bin),
                "draw",
                f"--block={prep.label}",
                f"--variant={block.name}",
                f"--pdk={pdk.name}",
                f"--diagram={prep.diagram}",
                f"--descriptors={prep.descriptors}",
                f"--pdks={prep.pdks_arg}",
                f"--pdk-descriptors={prep.pdk_descriptors}",
                f"--parameters-text={prep.parameters_text}",
                f"--parameters={prep.parameters}",
                f"--circuit-in={prep.circuit}",
                f"--images={prep.images}",
                f"--pdk-descriptor={prep.descriptor}",
                f"--declarations={prep.declared}",
                f"--statements={prep.statements}",
                f"--rows={prep.rows}",
                f"--expanded={expanded_path}",
                f"--gds={work / 'drawn.gds'}",
                f"--cells={cells_path}",
                f"--drawing={work / 'drawing.binpb'}",
                f"--drawn-circuit={work / 'drawn_circuit.binpb'}",
                f"--circuit={work / 'circuit.binpb'}",
            ],
            f"draw on {name}",
        )
        library = cell_pb2.Library.FromString(cells_path.read_bytes())
    return from_library(library)
