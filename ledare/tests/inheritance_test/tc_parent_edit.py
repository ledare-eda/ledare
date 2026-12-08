# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Layout edit for `tc_parent`: when `join_x1_well` is set, adds an `nwell`
bridge joining `MP_TOP`'s n-well to `X1`'s n-well while leaving mirrored `X2`'s
n-well separate."""

from __future__ import annotations

import argparse
from pathlib import Path

import gdstk

from ledare.layout import cell_pb2, golden_pb2
from ledare.layout.gds import TIMESTAMP
from ledare.pdk import pdk_pb2
from ledare.tests.inheritance_test.inheritance_pb2 import TapParentParameters


def _rect(x0: int, y0: int, x1: int, y1: int) -> cell_pb2.Rect:
    return cell_pb2.Rect(x0=x0, y0=y0, x1=x1, y1=y1)


def _shape_key(
    shape: cell_pb2.Shape,
) -> tuple[str, str, int, int, int, int, bool, str]:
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
    rects = [s.rect for s in geometry.shapes] + [p.rect for p in geometry.pins]
    return _rect(
        min(r.x0 for r in rects),
        min(r.y0 for r in rects),
        max(r.x1 for r in rects),
        max(r.y1 for r in rects),
    )


def _rects_bbox(rects: list[cell_pb2.Rect]) -> cell_pb2.Rect:
    return _rect(
        min(r.x0 for r in rects),
        min(r.y0 for r in rects),
        max(r.x1 for r in rects),
        max(r.y1 for r in rects),
    )


def _transform_rect(r: cell_pb2.Rect, pl: cell_pb2.Placement) -> cell_pb2.Rect:
    def pt(x: int, y: int) -> tuple[int, int]:
        if pl.mirror:
            y = -y
        rot = pl.rotation % 360
        if rot == 0:
            rx, ry = x, y
        elif rot == 90:
            rx, ry = -y, x
        elif rot == 180:
            rx, ry = -x, -y
        elif rot == 270:
            rx, ry = y, -x
        else:
            raise ValueError(f"unsupported rotation {pl.rotation}")
        return rx + pl.x, ry + pl.y

    ax, ay = pt(r.x0, r.y0)
    bx, by = pt(r.x1, r.y1)
    return _rect(min(ax, bx), min(ay, by), max(ax, bx), max(ay, by))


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

    params = TapParentParameters.FromString(Path(args.parameters_file).read_bytes())
    if not params.join_x1_well:
        Path(args.cells).write_bytes(Path(args.cells_in).read_bytes())
        Path(args.gds).write_bytes(Path(args.gds_in).read_bytes())
        Path(args.drawing).write_bytes(Path(args.drawing_in).read_bytes())
        return

    pdk = pdk_pb2.Pdk.FromString(Path(args.pdk_descriptor).read_bytes())
    layers = {layer.name: layer.gds for layer in pdk.layout.layers}
    library = cell_pb2.Library.FromString(Path(args.cells_in).read_bytes())
    (top,) = [c for c in library.cells if c.name == library.top]

    own_wells = [s for s in top.geometry.shapes if s.layer == "nwell"]
    if not own_wells:
        raise ValueError("tc_parent has no top-level nwell shape")
    own_bb = _rects_bbox([s.rect for s in own_wells])

    (x1_pl,) = [pl for pl in top.geometry.placements if pl.name == "X1"]
    (x1_cell,) = [c for c in library.cells if c.name == x1_pl.cell]
    x1_wells = [
        _transform_rect(s.rect, x1_pl)
        for s in x1_cell.geometry.shapes
        if s.layer == "nwell"
    ]
    if not x1_wells:
        raise ValueError("tc_leaf has no nwell shape")
    x1_bb = _rects_bbox(x1_wells)

    bx0 = max(own_bb.x0, x1_bb.x0)
    bx1 = min(own_bb.x1, x1_bb.x1)
    if bx1 - bx0 < 1000:
        raise ValueError(f"insufficient nwell x-overlap: {own_bb} vs {x1_bb}")
    by0 = min(own_bb.y1, x1_bb.y1) - 200
    by1 = max(own_bb.y0, x1_bb.y0) + 200
    if by1 <= by0:
        raise ValueError(f"nwells already overlap vertically: {own_bb} vs {x1_bb}")

    bridge = cell_pb2.Shape(
        layer="nwell",
        net=own_wells[0].net,
        rect=_rect(bx0, by0, bx1, by1),
        source=cell_pb2.Shape.BLOCK,
    )
    top.geometry.shapes.append(bridge)

    gds = gdstk.read_gds(args.gds_in)
    (gds_top,) = [
        c for c in gds.cells if isinstance(c, gdstk.Cell) and c.name == library.top
    ]
    scale = 1e-9 / gds.unit
    gds_layer = layers["nwell"]
    gds_top.add(
        gdstk.rectangle(
            (bx0 * scale, by0 * scale),
            (bx1 * scale, by1 * scale),
            layer=gds_layer.layer,
            datatype=gds_layer.datatype,
        )
    )

    drawing = golden_pb2.Drawing.FromString(Path(args.drawing_in).read_bytes())
    (drawn_top,) = [c for c in drawing.cells if c.name == library.top]
    cs = cell_pb2.Shape()
    cs.CopyFrom(bridge)
    cs.ClearField("source")
    drawn_top.geometry.shapes.append(cs)
    drawn_top.geometry.shapes.sort(key=_shape_key)
    drawing.bbox.CopyFrom(_bbox(top.geometry))

    gds.write_gds(args.gds, timestamp=TIMESTAMP)
    Path(args.drawing).write_bytes(drawing.SerializeToString(deterministic=True))
    Path(args.cells).write_bytes(library.SerializeToString(deterministic=True))


if __name__ == "__main__":
    main()
