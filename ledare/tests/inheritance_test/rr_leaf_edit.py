# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Layout edit for `rr_leaf`: extends a clean `m3` stub from `sig`'s column
horizontally across `R1`'s poly resistor body so `R1` has a genuine
`routing_over_resistors` finding on sky130A."""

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

    # Resistor body is the poly shape marked by `polyres`.
    res_marks = [s.rect for s in top.geometry.shapes if s.layer == "polyres"]
    if not res_marks:
        raise ValueError("rr_leaf has no polyres marker shape")
    body = max(res_marks, key=lambda r: (r.x1 - r.x0) * (r.y1 - r.y0))

    sig_m3 = [s.rect for s in top.geometry.shapes if s.layer == "m3" and s.net == "sig"]
    if not sig_m3:
        raise ValueError("rr_leaf has no m3 shape on sig")
    anchor = min(sig_m3, key=lambda r: r.x0)

    cy = ((body.y0 + body.y1) // 2 // pdk.grid_nm) * pdk.grid_nm
    stub = _rect(body.x0 - 200, cy - 250, anchor.x0 + 200, cy + 250)
    added = cell_pb2.Shape(
        layer="m3",
        net="sig",
        rect=stub,
        source=cell_pb2.Shape.BLOCK,
    )
    top.geometry.shapes.append(added)

    gds = gdstk.read_gds(args.gds_in)
    (gds_top,) = [
        c for c in gds.cells if isinstance(c, gdstk.Cell) and c.name == library.top
    ]
    scale = 1e-9 / gds.unit
    gds_layer = layers["m3"]
    gds_top.add(
        gdstk.rectangle(
            (stub.x0 * scale, stub.y0 * scale),
            (stub.x1 * scale, stub.y1 * scale),
            layer=gds_layer.layer,
            datatype=gds_layer.datatype,
        )
    )

    drawing = golden_pb2.Drawing.FromString(Path(args.drawing_in).read_bytes())
    (drawn_top,) = [c for c in drawing.cells if c.name == library.top]
    cs = cell_pb2.Shape()
    cs.CopyFrom(added)
    cs.ClearField("source")
    drawn_top.geometry.shapes.append(cs)
    drawn_top.geometry.shapes.sort(key=_shape_key)
    drawing.bbox.CopyFrom(_bbox(top.geometry))

    gds.write_gds(args.gds, timestamp=TIMESTAMP)
    Path(args.drawing).write_bytes(drawing.SerializeToString(deterministic=True))
    Path(args.cells).write_bytes(library.SerializeToString(deterministic=True))


if __name__ == "__main__":
    main()
