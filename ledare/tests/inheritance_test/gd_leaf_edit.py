# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Layout edit for `gd_leaf`: adds two parallel square-turn L-shapes on `m4`
connected to `d` and `vdd` via 2-cut `via3` arrays above the transistor,
triggering exactly two `DMF.1_Metal4` package-deck guideline findings with no
DRC, LVS, or G13 errors while leaving the transistor body clear for `m4` fill."""

from __future__ import annotations

import argparse
from pathlib import Path

import gdstk

from ledare.layout import cell_pb2, golden_pb2
from ledare.layout.gds import TIMESTAMP
from ledare.pdk import pdk_pb2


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


def _column_m3(top: cell_pb2.Cell, net: str) -> cell_pb2.Rect:
    m3 = [s.rect for s in top.geometry.shapes if s.layer == "m3" and s.net == net]
    if not m3:
        raise ValueError(f"gd_leaf has no m3 column on {net}")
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

    pdk = pdk_pb2.Pdk.FromString(Path(args.pdk_descriptor).read_bytes())
    layers = {layer.name: layer.gds for layer in pdk.layout.layers}
    library = cell_pb2.Library.FromString(Path(args.cells_in).read_bytes())
    (top,) = [c for c in library.cells if c.name == library.top]

    d_col = _column_m3(top, "d")
    vdd_col = _column_m3(top, "vdd")
    g_col = _column_m3(top, "g")
    if not (d_col.x1 < vdd_col.x0 and vdd_col.x1 < g_col.x0):
        raise ValueError(
            f"unexpected column order: d={d_col}, vdd={vdd_col}, g={g_col}"
        )

    # Place two 260x260 via3 cuts stacked vertically near the top of `d_col`
    # and `vdd_col` (380 nm vertical gap >= 360 nm V3.2a, >= 140 nm enclosure
    # on every side) and run two concentric 1000 nm-wide m4 L-turns above the
    # cell with a 1200 nm horizontal corridor so `gd_parent_edit` can obstruct
    # it cleanly when `replace_marker` is enabled.
    top_y = max(d_col.y1, vdd_col.y1)
    via_bot_y0 = top_y - 1040
    via_bot_y1 = via_bot_y0 + 260
    via_top_y0 = top_y - 400
    via_top_y1 = via_top_y0 + 260
    arm_right = g_col.x1 + 5000

    def via_pair(col: cell_pb2.Rect, net: str) -> list[cell_pb2.Shape]:
        cx = ((col.x0 + col.x1) // 2 // pdk.grid_nm) * pdk.grid_nm
        return [
            cell_pb2.Shape(
                layer="via3",
                net=net,
                rect=_rect(cx - 130, via_bot_y0, cx + 130, via_bot_y1),
                source=cell_pb2.Shape.BLOCK,
            ),
            cell_pb2.Shape(
                layer="via3",
                net=net,
                rect=_rect(cx - 130, via_top_y0, cx + 130, via_top_y1),
                source=cell_pb2.Shape.BLOCK,
            ),
        ]

    # Vertical facing run: [via_bot_y0 - 160, top_y + 3200] -> > 4000 nm >> gap.
    # Horizontal corridor: [top_y + 4200, top_y + 5400] -> 1200 nm height,
    # horizontal facing run: [vdd_col.x1, arm_right] -> > 5500 nm >> 1200 nm.
    added: list[cell_pb2.Shape] = []
    added.extend(via_pair(d_col, "d"))
    added.extend(via_pair(vdd_col, "vdd"))
    added.extend(
        [
            # Outer L (`d`)
            cell_pb2.Shape(
                layer="m4",
                net="d",
                rect=_rect(d_col.x0, via_bot_y0 - 160, d_col.x1, top_y + 6400),
                source=cell_pb2.Shape.BLOCK,
            ),
            cell_pb2.Shape(
                layer="m4",
                net="d",
                rect=_rect(d_col.x0, top_y + 5400, arm_right, top_y + 6400),
                source=cell_pb2.Shape.BLOCK,
            ),
            # Inner L (`vdd`)
            cell_pb2.Shape(
                layer="m4",
                net="vdd",
                rect=_rect(vdd_col.x0, via_bot_y0 - 160, vdd_col.x1, top_y + 4200),
                source=cell_pb2.Shape.BLOCK,
            ),
            cell_pb2.Shape(
                layer="m4",
                net="vdd",
                rect=_rect(vdd_col.x0, top_y + 3200, arm_right, top_y + 4200),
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
