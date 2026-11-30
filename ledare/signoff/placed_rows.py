# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Rows and finished sign-off test diagrams run through Stick's and the
drawing program's Rust binaries (`stick_declarations`, `place_rows`,
`stick_expand`, `draw`, `finish_placed`), built on the shared
`ledare.layout.placed_rows_testing` runner for sign-off fixtures and tests
that read placed rows or draw testdata diagrams without Python's `Layout`
(proposals/done/layout_in_rust.md, step 17).

The programs and their descriptor sets are this library's data, found in the
runfiles by their paths, so that a fixture generator or test that uses it
carries neither Python's `Layout` nor the rows' Python placement binding."""

from __future__ import annotations

import hashlib
import tempfile
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from google.protobuf.message import Message

from ledare import runfiles as ledare_runfiles
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, placed_rows_testing
from ledare.layout.cell import (
    Cell,
    GuardRingStatement,
    Shape,
    TapRowRecord,
    TransistorRowRecord,
    from_library,
)
from ledare.layout.geometry import Rect
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block, Generator

PACKAGE = "//ledare/signoff"
_RUNFILES = ledare_runfiles.own_path("ledare/signoff")
_STICK = ledare_runfiles.own_path("ledare/layout/stick")
_DRAW = ledare_runfiles.own_path("ledare/layout/draw/draw")
_FINISH_PLACED = ledare_runfiles.own_path("ledare/layout/draw/finish_placed")

# The PDKs that the sign-off diagrams are typed on.
PDKS = placed_rows_testing.PDKS

frame_of = placed_rows_testing.frame_of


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


def _rect(rect: cell_pb2.Rect) -> Rect:
    return Rect(rect.x0, rect.y0, rect.x1, rect.y1)


def _children_digest(children: Sequence[Cell], pdk: Pdk) -> bytes:
    """SHA-256 of `children`'s Libraries in sorted order, for `DiagramLayout`'s
    cell cache."""
    if not children:
        return b""
    libraries = sorted(
        child.library(pdk.name).SerializeToString(deterministic=True)
        for child in children
    )
    digest = hashlib.sha256()
    for library in libraries:
        digest.update(len(library).to_bytes(8, "little"))
        digest.update(library)
    return digest.digest()


def rows(block: Block, name: str, pdk: Pdk, text: str) -> PlacedRows:
    """Places the rows declared by the stick diagram `text` (named `name`)
    for `block` on `pdk`, running `stick_declarations`, `place_rows`,
    `draw --placed` and `finish_placed --records`."""
    finish_placed_bin = placed_rows_testing.runfile(_FINISH_PLACED)
    descriptors = placed_rows_testing.runfile(f"{_RUNFILES}/diagrams_descriptors.binpb")
    label = f"{PACKAGE}:{name.removesuffix('.stk')}"

    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        ran = placed_rows_testing.run_stick_placed(
            work,
            block,
            pdk,
            label=label,
            descriptors=descriptors,
            text=text,
            name=name,
            pdks=PDKS,
        )
        records_path = work / "records.binpb"
        placed_rows_testing.run(
            [
                str(finish_placed_bin),
                f"--placed={ran.placed_path}",
                f"--declarations={ran.prepared.declared}",
                f"--circuit-in={ran.prepared.circuit}",
                f"--pdk-descriptor={ran.prepared.descriptor}",
                f"--records={records_path}",
            ],
            f"finish_placed --records on {name}",
        )
        drawn_placed = ran.placed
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


def of_block(
    block: Block,
    name: str,
    pdk: Pdk,
    children: Sequence[Cell] = (),
    parameters: Message | None = None,
) -> Cell:
    """Draws `block` on `pdk` from the sign-off testdata diagram `name` and
    finishes it through the Rust pipeline (`stick_declarations`, `place_rows`,
    `stick_expand`, `draw`), without loading Python's `Layout`. Diagrams that
    declare `def` subcells are not supported here and are refused by
    `stick_declarations`."""
    expand_bin = placed_rows_testing.runfile(f"{_STICK}/expansion/stick_expand")
    draw_bin = placed_rows_testing.runfile(_DRAW)
    descriptors = placed_rows_testing.runfile(f"{_RUNFILES}/diagrams_descriptors.binpb")
    diagram_path = placed_rows_testing.runfile(f"{_RUNFILES}/testdata/{name}")
    label = f"{PACKAGE}:{name.removesuffix('.stk')}"

    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        prep = placed_rows_testing.prepare_stick(
            work,
            block,
            pdk,
            label=label,
            descriptors=descriptors,
            path=diagram_path,
            name=name,
            parameters=parameters,
            children=children,
            pdks=PDKS,
        )
        expanded_path = work / "expanded.binpb"
        cells_path = work / "cells.binpb"

        placed_rows_testing.run(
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
        placed_rows_testing.run(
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
                *prep.draw_child_flags,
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


@dataclass(frozen=True)
class DrawnLayout:
    """A schematic and its finished cell drawn from a sign-off testdata
    diagram."""

    cell: Cell
    schematic: Block


@dataclass(frozen=True)
class DiagramLayout:
    """A sign-off testdata diagram drawn through the Rust pipeline
    (`of_block`), callable like `drawers/diagram_drawer.py`'s `DiagramLayout` without
    loading Python's `Layout`.

    Cells are cached by the parameters, the `Pdk` object's identity (keeping
    a reference to `Pdk` so its identity is never reused, per
    `decisions/layout_library.md`) and `children`'s serialized libraries.
    Diagrams with `def` subcells are refused by `stick_declarations`."""

    schematic: Generator[Any]
    name: str
    _cache: dict[tuple[bytes, int, bytes], tuple[Pdk, Cell]] = field(
        default_factory=dict, repr=False, compare=False
    )

    def __call__(
        self,
        parameters: Message,
        pdk: Pdk,
        children: Sequence[Cell] = (),
    ) -> Cell:
        key = (
            parameters.SerializeToString(deterministic=True),
            id(pdk),
            _children_digest(children, pdk),
        )
        entry = self._cache.get(key)
        if entry is None:
            block = self.schematic(parameters, pdk)
            entry = (
                pdk,
                of_block(
                    block,
                    self.name,
                    pdk,
                    children=children,
                    parameters=parameters,
                ),
            )
            self._cache[key] = entry
        return entry[1]

    def draw(
        self,
        parameters: Message,
        pdk: Pdk,
        children: Sequence[Cell] = (),
    ) -> DrawnLayout:
        block = self.schematic(parameters, pdk)
        return DrawnLayout(self(parameters, pdk, children), block)


def layout(schematic: Generator[Any], name: str) -> DiagramLayout:
    """The layout of `schematic` drawn from the sign-off testdata diagram
    `name` through the Rust pipeline."""
    return DiagramLayout(schematic, name)


def reference(generator: str, name: str, located: bool = False) -> str:
    """The reference to the layout of `generator`, a schematic generator's
    "module:function", drawn from the diagram `name`, as the build writes a
    block's (`DiagramLayout.of`), each file by its rlocation path, or
    `located` by its path in the runfiles."""
    fields = {
        "generator": generator,
        "block": f"{PACKAGE}:{name.removesuffix('.stk')}",
        "diagram": f"{_RUNFILES}/testdata/{name}",
        "descriptors": f"{_RUNFILES}/diagrams_descriptors.binpb",
        "pdks": ",".join(PDKS),
        "declarations": f"{_STICK}/expansion/stick_declarations",
        "expand": f"{_STICK}/expansion/stick_expand",
        "pdk_descriptors": f"{_STICK}/frontend/pdk_descriptors.binpb",
        "draw": _DRAW,
        "subcell_depth": "1",
    }
    if located:
        for key in (
            "diagram",
            "descriptors",
            "declarations",
            "expand",
            "pdk_descriptors",
            "draw",
        ):
            fields[key] = str(placed_rows_testing.runfile(fields[key]))
    return "stick:" + ";".join(f"{k}={v}" for k, v in fields.items())
