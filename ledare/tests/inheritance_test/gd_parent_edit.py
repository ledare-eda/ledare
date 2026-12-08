# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Layout edit for `gd_parent`: when `replace_marker` is set, runs a parent
`m4` bar on `g` through the horizontal corridor of mirrored `X1`'s `DMF.1_Metal4`
square-turn bus (eliminating `X1`'s 2 markers) and draws a new parent-owned pair
of parallel `m4` square turns below `X1` (producing the exact same count of 2
`DMF.1_Metal4` markers at completely different coordinates)."""

from __future__ import annotations

import argparse
from pathlib import Path

import gdstk

from ledare.layout import cell_pb2, golden_pb2
from ledare.layout.gds import TIMESTAMP
from ledare.pdk import pdk_pb2
from ledare.tests.inheritance_test.inheritance_pb2 import GuidelineParentParameters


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


def _x1_column_m3(
    x1_cell: cell_pb2.Cell, x1_pl: cell_pb2.Placement, net: str
) -> cell_pb2.Rect:
    m3 = [
        _transform_rect(s.rect, x1_pl)
        for s in x1_cell.geometry.shapes
        if s.layer == "m3" and s.net == net
    ]
    if not m3:
        raise ValueError(f"X1 has no m3 column on {net}")
    return max(m3, key=lambda r: r.y1 - r.y0)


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

    params = GuidelineParentParameters.FromString(
        Path(args.parameters_file).read_bytes()
    )
    if not params.replace_marker and not params.prune_fill:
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

    d_col = _x1_column_m3(x1_cell, x1_pl, "d")
    vdd_col = _x1_column_m3(x1_cell, x1_pl, "vdd")
    g_col = _x1_column_m3(x1_cell, x1_pl, "g")

    def via_pair_at(col: cell_pb2.Rect, net: str, y0: int) -> list[cell_pb2.Shape]:
        cx = ((col.x0 + col.x1) // 2 // pdk.grid_nm) * pdk.grid_nm
        return [
            cell_pb2.Shape(
                layer="via3",
                net=net,
                rect=_rect(cx - 130, y0, cx + 130, y0 + 260),
                source=cell_pb2.Shape.BLOCK,
            ),
            cell_pb2.Shape(
                layer="via3",
                net=net,
                rect=_rect(cx - 130, y0 + 640, cx + 130, y0 + 900),
                source=cell_pb2.Shape.BLOCK,
            ),
        ]

    added: list[cell_pb2.Shape] = []
    if params.prune_fill:
        # Run a horizontal parent `m4` strap on `g` straight across the vertical
        # middle of X1's transistor body so the fill pruner removes X1's m4 fill
        # squares (`SignoffReport.removed_fill`), well below X1's `DMF.1_Metal4`
        # bus turns above `top_y`.
        x1_boxes = [_transform_rect(s.rect, x1_pl) for s in x1_cell.geometry.shapes]
        x1_x0 = min(r.x0 for r in x1_boxes)
        x1_x1 = max(r.x1 for r in x1_boxes)
        y_mid = ((g_col.y0 + g_col.y1) // 2 // pdk.grid_nm) * pdk.grid_nm
        added.extend(via_pair_at(g_col, "g", y_mid - 450))
        added.append(
            cell_pb2.Shape(
                layer="m4",
                net="g",
                rect=_rect(x1_x0 + 500, y_mid - 650, x1_x1 - 500, y_mid + 650),
                source=cell_pb2.Shape.BLOCK,
            )
        )

    if params.replace_marker:
        # Find X1's horizontal m4 corridor between `d` (outer) and `vdd` (inner).
        d_m4 = [
            _transform_rect(s.rect, x1_pl)
            for s in x1_cell.geometry.shapes
            if s.layer == "m4" and s.net == "d"
        ]
        vdd_m4 = [
            _transform_rect(s.rect, x1_pl)
            for s in x1_cell.geometry.shapes
            if s.layer == "m4" and s.net == "vdd"
        ]
        d_horiz = max(d_m4, key=lambda r: r.x1 - r.x0)
        vdd_horiz = max(vdd_m4, key=lambda r: r.x1 - r.x0)
        corr_y0 = vdd_horiz.y1
        corr_y1 = d_horiz.y0
        if corr_y1 - corr_y0 < 1000:
            raise ValueError(
                f"unexpected horizontal corridor: vdd={vdd_horiz}, d={d_horiz}"
            )

        # 1. Obstruct X1's horizontal corridor with a pure-rectangle parent `m4`
        #    bar on `g`, staying >= 360 nm clear of `vdd_col` (and `d_col`) so
        #    it shorts nothing, creates no turns of its own, and eliminates both
        #    of X1's `DMF.1_Metal4` markers.
        corr_mid_y = ((corr_y0 + corr_y1) // 2 // pdk.grid_nm) * pdk.grid_nm
        g_cx = ((g_col.x0 + g_col.x1) // 2 // pdk.grid_nm) * pdk.grid_nm
        obstruct_x0 = min(d_horiz.x0, vdd_horiz.x0) + 500
        obstruct_x1 = min(vdd_col.x0 - 400, g_col.x1)
        added.extend(
            [
                cell_pb2.Shape(
                    layer="m3",
                    net="g",
                    rect=_rect(g_col.x0, g_col.y1 - 200, g_col.x1, corr_mid_y + 240),
                    source=cell_pb2.Shape.BLOCK,
                ),
                cell_pb2.Shape(
                    layer="via3",
                    net="g",
                    rect=_rect(
                        g_cx - 570, corr_mid_y - 130, g_cx - 310, corr_mid_y + 130
                    ),
                    source=cell_pb2.Shape.BLOCK,
                ),
                cell_pb2.Shape(
                    layer="via3",
                    net="g",
                    rect=_rect(
                        g_cx + 70, corr_mid_y - 130, g_cx + 330, corr_mid_y + 130
                    ),
                    source=cell_pb2.Shape.BLOCK,
                ),
                cell_pb2.Shape(
                    layer="m3",
                    net="g",
                    rect=_rect(
                        g_cx - 730, corr_mid_y - 240, g_cx + 490, corr_mid_y + 240
                    ),
                    source=cell_pb2.Shape.BLOCK,
                ),
                cell_pb2.Shape(
                    layer="m4",
                    net="g",
                    rect=_rect(
                        min(obstruct_x0, g_cx - 730),
                        corr_mid_y - 240,
                        max(obstruct_x1, g_cx + 490),
                        corr_mid_y + 240,
                    ),
                    source=cell_pb2.Shape.BLOCK,
                ),
            ]
        )

        # 2. Add a brand-new parent-owned pair of parallel m4 L-turns BELOW X1
        #    connected to `d_col` and `vdd_col` (2 brand-new DMF.1_Metal4 markers
        #    at completely different coordinates, equal count = 2!).
        bot_y = min(d_col.y0, vdd_col.y0)
        added.extend(via_pair_at(d_col, "d", bot_y + 140))
        added.extend(via_pair_at(vdd_col, "vdd", bot_y + 140))
        arm_left = min(g_col.x0, vdd_col.x0, d_col.x0) - 5000
        added.extend(
            [
                cell_pb2.Shape(
                    layer="m4",
                    net="d",
                    rect=_rect(d_col.x0, bot_y - 6400, d_col.x1, bot_y + 1200),
                    source=cell_pb2.Shape.BLOCK,
                ),
                cell_pb2.Shape(
                    layer="m4",
                    net="d",
                    rect=_rect(arm_left, bot_y - 6400, d_col.x1, bot_y - 5400),
                    source=cell_pb2.Shape.BLOCK,
                ),
                cell_pb2.Shape(
                    layer="m4",
                    net="vdd",
                    rect=_rect(vdd_col.x0, bot_y - 4200, vdd_col.x1, bot_y + 1200),
                    source=cell_pb2.Shape.BLOCK,
                ),
                cell_pb2.Shape(
                    layer="m4",
                    net="vdd",
                    rect=_rect(arm_left, bot_y - 4200, vdd_col.x1, bot_y - 3200),
                    source=cell_pb2.Shape.BLOCK,
                ),
            ]
        )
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
