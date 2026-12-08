# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Layout edit for `mc_leaf`: adds a 2-cut `via1` tab on `d1`'s Metal1 (left
of the cell) with 80 nm `m2` enclosure (< GF180MCU's 120 nm `V1.4iii`
guideline, >= 60 nm `V1.4` rule), so both KLayout's guideline deck and Ledare's
`matched_cuts` agree on `M1: via1 = 0.080 um`."""

from __future__ import annotations

import argparse
from pathlib import Path

import gdstk

from ledare.layout import cell_pb2, golden_pb2
from ledare.layout.gds import TIMESTAMP
from ledare.pdk import pdk_pb2
from ledare.tests.inheritance_test.inheritance_pb2 import MatchedLeafParameters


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

    params = MatchedLeafParameters.FromString(Path(args.parameters_file).read_bytes())
    if not params.shrink_via1_m2:
        Path(args.cells).write_bytes(Path(args.cells_in).read_bytes())
        Path(args.gds).write_bytes(Path(args.gds_in).read_bytes())
        Path(args.drawing).write_bytes(Path(args.drawing_in).read_bytes())
        return

    pdk = pdk_pb2.Pdk.FromString(Path(args.pdk_descriptor).read_bytes())
    layers = {layer.name: layer.gds for layer in pdk.layout.layers}
    library = cell_pb2.Library.FromString(Path(args.cells_in).read_bytes())
    (top,) = [c for c in library.cells if c.name == library.top]
    bb = _bbox(top.geometry)
    d1_m1 = [s.rect for s in top.geometry.shapes if s.layer == "m1" and s.net == "d1"]
    if not d1_m1:
        raise ValueError("mc_leaf has no m1 shape on d1")
    anchor = min(d1_m1, key=lambda r: r.x0)

    # Place a clean m1 tab extending left of the cell's bbox, bridged from M1's
    # d1 Metal1 strap into open space (clear of all existing shapes). Wide
    # 220 nm x-endcaps avoid DMF.5 while 80 nm y-enclosure on m2 triggers both
    # KLayout's V1.4iii guideline and Ledare's matched_cuts at 0.080 um.
    cy = ((anchor.y0 + anchor.y1) // 2 // pdk.grid_nm) * pdk.grid_nm
    pad_x1 = bb.x0 - 600
    pad_x0 = pad_x1 - 1320
    # Two 260x260 via1 cuts spaced 360 nm apart, 220 nm inside x-ends and 160 nm inside y-sides of m1 pad.
    c1 = _rect(pad_x0 + 220, cy - 130, pad_x0 + 480, cy + 130)
    c2 = _rect(pad_x0 + 840, cy - 130, pad_x0 + 1100, cy + 130)
    m1_pad = _rect(pad_x0, cy - 290, pad_x1, cy + 290)
    m1_bridge = _rect(pad_x1 - 100, cy - 140, anchor.x0 + 200, cy + 140)
    # m2 pad has 220 nm x-endcaps (no DMF.5) and 80 nm y-enclosure -> V1.4iii & matched_cuts = 0.080 um.
    m2_pad = _rect(c1.x0 - 220, c1.y0 - 80, c2.x1 + 220, c2.y1 + 80)

    added = [
        cell_pb2.Shape(layer="m1", net="d1", rect=m1_pad, source=cell_pb2.Shape.BLOCK),
        cell_pb2.Shape(
            layer="m1", net="d1", rect=m1_bridge, source=cell_pb2.Shape.BLOCK
        ),
        cell_pb2.Shape(layer="via1", net="d1", rect=c1, source=cell_pb2.Shape.BLOCK),
        cell_pb2.Shape(layer="via1", net="d1", rect=c2, source=cell_pb2.Shape.BLOCK),
        cell_pb2.Shape(layer="m2", net="d1", rect=m2_pad, source=cell_pb2.Shape.BLOCK),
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
