# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The unfinished block's edit of what its stick diagram drew, unfinished.stk
(`layout_edit` of `ledare_block`): the shapes that break a rule on purpose
and that no diagram draws, as every width that a diagram states is the
layer's least at the least, and an n-well stands only where the rows draw
one. By its parameters on the process:

- `stub`: a stub of m1 `stub` wide, of the gate's net, from the middle of
  the gate's run on m1 out to its right, `STUB_NM` beyond the run, which
  breaks DRC's width rule where it is under m1's least;
- `latch_up`: an n-well between the transistor's row and its tap's, from
  `WELL_TO_TAP_NM` above the tap to `WELL_SPACE_NM` below the transistor's
  diffusion, reaching `latch_up` past both rows' ends, which the rows,
  placed before it, never see, and around which the transistor's furthest
  point stands beyond the PDK's tap distance.

It writes the cells, the drawn GDS and the golden's Drawing again, each with
the shapes added. The golden test, `unfinished_layout_golden`, holds the
Drawing to the cells, and reads no GDS; `unfinished_edit_test` holds what the
drawn GDS gains to what the cells gain, each shape on its layer's GDS layer
and datatype as the PDK's descriptor names them; and the fixture's DRC and
tap distance tests read the GDS and the cells' records as every check does.

    unfinished_edit --pdk=<pdk> --parameters-file=<binpb>
        --pdk-descriptor=<binpb> --cells-in=<binpb> --gds-in=<gds>
        --drawing-in=<binpb> --cells=<binpb> --gds=<gds> --drawing=<binpb>
"""

from __future__ import annotations

import argparse
from pathlib import Path

import gdstk

from ledare import units
from ledare.layout import cell_pb2, golden_pb2
from ledare.layout.gds import TIMESTAMP
from ledare.pdk import pdk_pb2
from ledare.tests.known_failure_test.unfinished_pb2 import UnfinishedParameters

# How far the stub runs past the gate's run.
STUB_NM = 1000

# The n-well's space to the tap's diffusion below it and to the
# transistor's above it: under the 1 um within which GF180MCU's LU.3 holds
# a transistor to 15 um of its tap, and the tap's.
WELL_SPACE_NM = 600
WELL_TO_TAP_NM = 1000


def _snap(value: int, grid: int, up: bool) -> int:
    return -((-value) // grid) * grid if up else (value // grid) * grid


def _rect(x0: int, y0: int, x1: int, y1: int) -> cell_pb2.Rect:
    return cell_pb2.Rect(x0=x0, y0=y0, x1=x1, y1=y1)


def _gate_run(geometry: cell_pb2.Geometry) -> cell_pb2.Rect:
    """The gate's run on m1: the longest of the gate's net's m1 shapes."""
    runs = [s.rect for s in geometry.shapes if s.layer == "m1" and s.net == "g"]
    if not runs:
        raise ValueError("the drawn cell has no m1 of the gate's net, g")
    return max(runs, key=lambda r: max(r.x1 - r.x0, r.y1 - r.y0))


def _stub(geometry: cell_pb2.Geometry, width: int, grid: int) -> cell_pb2.Shape:
    """A stub of m1 `width` wide from the middle of the gate's run, across
    it, out `STUB_NM` past its side."""
    run = _gate_run(geometry)
    if run.y1 - run.y0 >= run.x1 - run.x0:
        middle = _snap((run.y0 + run.y1) // 2, grid, up=True)
        rect = _rect((run.x0 + run.x1) // 2, middle, run.x1 + STUB_NM, middle + width)
    else:
        middle = _snap((run.x0 + run.x1) // 2, grid, up=True)
        rect = _rect(middle, (run.y0 + run.y1) // 2, middle + width, run.y1 + STUB_NM)
    return cell_pb2.Shape(layer="m1", net="g", rect=rect, source=cell_pb2.Shape.BLOCK)


def _well(geometry: cell_pb2.Geometry, reach: int, grid: int) -> cell_pb2.Shape:
    """An n-well between the transistor's row and the tap's row right below
    it, reaching `reach` past both rows' ends."""
    (row,) = geometry.transistor_rows
    below = [t.tap for t in geometry.tap_rows if t.tap.y1 <= row.active.y0]
    if not below:
        raise ValueError("the drawn cell has no tap row below its transistor's")
    tap = max(below, key=lambda r: r.y1)
    rect = _rect(
        _snap(min(row.active.x0, tap.x0) - reach, grid, up=False),
        _snap(tap.y1 + WELL_TO_TAP_NM, grid, up=True),
        _snap(max(row.active.x1, tap.x1) + reach, grid, up=True),
        _snap(row.active.y0 - WELL_SPACE_NM, grid, up=False),
    )
    if rect.y1 <= rect.y0:
        raise ValueError(
            f"the rows stand {row.active.y0 - tap.y1} nm apart, too near for an "
            "n-well between them"
        )
    return cell_pb2.Shape(layer="nwell", rect=rect, source=cell_pb2.Shape.BLOCK)


def _shape_key(shape: cell_pb2.Shape) -> tuple[str, str, int, int, int, int, bool, str]:
    """The canonical form's shape key (draw/finishing_files.rs's
    `canonical`), in its exact order: every field of `cell_pb2.Shape` except
    `source`, which the canonical form clears."""
    r = shape.rect
    return (
        shape.layer,
        shape.net,
        r.x0,
        r.y0,
        r.x1,
        r.y1,
        shape.relaxed_strip,
        shape.scope,
    )


def _bbox(geometry: cell_pb2.Geometry) -> cell_pb2.Rect:
    """The box of the cell's shapes and pins, as the golden's Drawing holds
    it."""
    rects = [s.rect for s in geometry.shapes] + [p.rect for p in geometry.pins]
    return _rect(
        min(r.x0 for r in rects),
        min(r.y0 for r in rects),
        max(r.x1 for r in rects),
        max(r.y1 for r in rects),
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    for flag in (
        "--pdk",
        "--parameters-file",
        "--pdk-descriptor",
        "--cells-in",
        "--gds-in",
        "--drawing-in",
        "--cells",
        "--gds",
        "--drawing",
    ):
        parser.add_argument(flag, required=True)
    args = parser.parse_args()

    parameters = UnfinishedParameters.FromString(
        Path(args.parameters_file).read_bytes()
    )
    pdk = pdk_pb2.Pdk.FromString(Path(args.pdk_descriptor).read_bytes())
    if pdk.name != args.pdk:
        raise ValueError(f"the descriptor is {pdk.name}'s, not {args.pdk}'s")
    grid = pdk.grid_nm
    library = cell_pb2.Library.FromString(Path(args.cells_in).read_bytes())
    (top,) = [c for c in library.cells if c.name == library.top]
    geometry = top.geometry

    added = []
    if parameters.HasField("stub"):
        added.append(_stub(geometry, units.length_nm(parameters.stub), grid))
    if parameters.HasField("latch_up"):
        added.append(_well(geometry, units.length_nm(parameters.latch_up), grid))
    geometry.shapes.extend(added)

    layers = {layer.name: layer.gds for layer in pdk.layout.layers}
    gds = gdstk.read_gds(args.gds_in)
    (cell,) = [
        c for c in gds.cells if isinstance(c, gdstk.Cell) and c.name == library.top
    ]
    scale = 1e-9 / gds.unit
    for shape in added:
        r = shape.rect
        gds_layer = layers[shape.layer]
        cell.add(
            gdstk.rectangle(
                (r.x0 * scale, r.y0 * scale),
                (r.x1 * scale, r.y1 * scale),
                layer=gds_layer.layer,
                datatype=gds_layer.datatype,
            )
        )
    gds.write_gds(args.gds, timestamp=TIMESTAMP)

    # `--drawing-in`'s cells are already canonical (written by the drawing
    # program's finishing files), and this edit only appends shapes to the top
    # cell; `unfinished*_layout_golden` holds the result to Rust's
    # `canonical(library.cells)`.
    drawing = golden_pb2.Drawing.FromString(Path(args.drawing_in).read_bytes())
    (drawn_top,) = [c for c in drawing.cells if c.name == library.top]
    for shape in added:
        canonical_shape = cell_pb2.Shape()
        canonical_shape.CopyFrom(shape)
        canonical_shape.ClearField("source")
        drawn_top.geometry.shapes.append(canonical_shape)
    drawn_top.geometry.shapes.sort(key=_shape_key)
    drawing.bbox.CopyFrom(_bbox(geometry))
    Path(args.drawing).write_bytes(drawing.SerializeToString(deterministic=True))
    Path(args.cells).write_bytes(library.SerializeToString(deterministic=True))


if __name__ == "__main__":
    main()
