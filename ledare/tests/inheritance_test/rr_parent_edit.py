# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Layout edit for `rr_parent`: when `add_parent_crossing` is set, lands a
2-cut `via3` on `X1`'s `sig` pin and runs a parent-owned `m4` bar across
`X1:R1`'s body so `X1:R1` becomes parent-owned."""

from __future__ import annotations

import argparse
from pathlib import Path

import gdstk

from ledare.layout import cell_pb2, golden_pb2
from ledare.layout.gds import TIMESTAMP
from ledare.pdk import pdk_pb2
from ledare.tests.inheritance_test.inheritance_pb2 import ResistorParentParameters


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

    params = ResistorParentParameters.FromString(
        Path(args.parameters_file).read_bytes()
    )
    if not params.add_parent_crossing:
        Path(args.cells).write_bytes(Path(args.cells_in).read_bytes())
        Path(args.gds).write_bytes(Path(args.gds_in).read_bytes())
        Path(args.drawing).write_bytes(Path(args.drawing_in).read_bytes())
        return

    pdk = pdk_pb2.Pdk.FromString(Path(args.pdk_descriptor).read_bytes())
    layers = {layer.name: layer.gds for layer in pdk.layout.layers}
    library = cell_pb2.Library.FromString(Path(args.cells_in).read_bytes())
    (top,) = [c for c in library.cells if c.name == library.top]

    (x1_pl,) = [pl for pl in top.geometry.placements if pl.name == "X1"]
    (x1_cell,) = [c for c in library.cells if c.name == x1_pl.cell]
    res_marks = [
        _transform_rect(s.rect, x1_pl)
        for s in x1_cell.geometry.shapes
        if s.layer == "polyres"
    ]
    if not res_marks:
        raise ValueError("rr_leaf has no polyres marker shape")
    body = max(res_marks, key=lambda r: (r.x1 - r.x0) * (r.y1 - r.y0))

    sig_m3 = [
        _transform_rect(s.rect, x1_pl)
        for s in x1_cell.geometry.shapes
        if s.layer == "m3" and s.net == "sig"
    ]
    if not sig_m3:
        raise ValueError("rr_leaf has no m3 shape on sig")
    # Pick the vertical sig_col m3 column (tallest m3 shape on sig).
    sig_col = max(sig_m3, key=lambda r: r.y1 - r.y0)

    # Land two 200x200 sky130A via3 cuts on sig_col (spaced 300 nm) and run a
    # wide m4 bar from sig_col across X1:R1's body at a different y than m3 stub.
    cx = ((sig_col.x0 + sig_col.x1) // 2 // pdk.grid_nm) * pdk.grid_nm
    cy = ((body.y0 + (body.y1 - body.y0) // 4) // pdk.grid_nm) * pdk.grid_nm
    v1 = _rect(cx - 100, cy - 350, cx + 100, cy - 150)
    v2 = _rect(cx - 100, cy + 150, cx + 100, cy + 350)
    m4_x0 = min(body.x0 - 200, cx - 250)
    m4_x1 = max(body.x1 + 200, cx + 250)
    m4_bar = _rect(m4_x0, cy - 500, m4_x1, cy + 500)

    added = [
        cell_pb2.Shape(layer="via3", net="sig", rect=v1, source=cell_pb2.Shape.BLOCK),
        cell_pb2.Shape(layer="via3", net="sig", rect=v2, source=cell_pb2.Shape.BLOCK),
        cell_pb2.Shape(layer="m4", net="sig", rect=m4_bar, source=cell_pb2.Shape.BLOCK),
    ]
    top.geometry.shapes.extend(added)

    gds = gdstk.read_gds(args.gds_in)
    (gds_top,) = [
        c for c in gds.cells if isinstance(c, gdstk.Cell) and c.name == library.top
    ]
    scale = 1e-9 / gds.unit
    drawing = golden_pb2.Drawing.FromString(Path(args.drawing_in).read_bytes())
    (drawn_top,) = [c for c in drawing.cells if c.name == library.top]

    for shape in added:
        r = shape.rect
        gds_layer = layers[shape.layer]
        gds_top.add(
            gdstk.rectangle(
                (r.x0 * scale, r.y0 * scale),
                (r.x1 * scale, r.y1 * scale),
                layer=gds_layer.layer,
                datatype=gds_layer.datatype,
            )
        )
        cs = cell_pb2.Shape()
        cs.CopyFrom(shape)
        cs.ClearField("source")
        drawn_top.geometry.shapes.append(cs)
    drawn_top.geometry.shapes.sort(key=_shape_key)
    drawing.bbox.CopyFrom(_bbox(top.geometry))

    gds.write_gds(args.gds, timestamp=TIMESTAMP)
    Path(args.drawing).write_bytes(drawing.SerializeToString(deterministic=True))
    Path(args.cells).write_bytes(library.SerializeToString(deterministic=True))


if __name__ == "__main__":
    main()
