# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Layout edit for the `two_child` inheritance fixtures:
- `unstated_via`: removes one cut from the parent's 2-cut `via3` on `d2` so
  that an authentic unstated single cut stands in the top cell;
- `add_second_cut`: adds a second `via2` cut (with enclosing `m2`/`m3` pads) in
  the top cell beside `X1`'s single `d: via2` cut so the parent fixes one of
  the child's single-cut connections while the child's other cuts stay
  inherited.
"""

from __future__ import annotations

import argparse
from pathlib import Path

import gdstk

from ledare.layout import cell_pb2, golden_pb2
from ledare.layout.gds import TIMESTAMP
from ledare.pdk import pdk_pb2
from ledare.tests.inheritance_test.inheritance_pb2 import TwoChildParameters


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


def _remove_gds_rect(
    cell: gdstk.Cell,
    layer: int,
    datatype: int,
    rect: cell_pb2.Rect,
    scale: float,
) -> None:
    tol = 2.0 * scale
    target = (rect.x0 * scale, rect.y0 * scale, rect.x1 * scale, rect.y1 * scale)
    for poly in list(cell.polygons):
        if poly.layer != layer or poly.datatype != datatype:
            continue
        bb = poly.bounding_box()
        if bb is None:
            continue
        if (
            abs(bb[0][0] - target[0]) <= tol
            and abs(bb[0][1] - target[1]) <= tol
            and abs(bb[1][0] - target[2]) <= tol
            and abs(bb[1][1] - target[3]) <= tol
        ):
            cell.remove(poly)
            return
    raise ValueError(f"no GDS polygon matched {rect} on ({layer}, {datatype})")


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

    params = TwoChildParameters.FromString(Path(args.parameters_file).read_bytes())
    if not params.unstated_via and not params.add_second_cut:
        Path(args.cells).write_bytes(Path(args.cells_in).read_bytes())
        Path(args.gds).write_bytes(Path(args.gds_in).read_bytes())
        Path(args.drawing).write_bytes(Path(args.drawing_in).read_bytes())
        return

    pdk = pdk_pb2.Pdk.FromString(Path(args.pdk_descriptor).read_bytes())
    layers = {layer.name: layer.gds for layer in pdk.layout.layers}
    library = cell_pb2.Library.FromString(Path(args.cells_in).read_bytes())
    (top,) = [c for c in library.cells if c.name == library.top]
    gds = gdstk.read_gds(args.gds_in)
    (gds_top,) = [
        c for c in gds.cells if isinstance(c, gdstk.Cell) and c.name == library.top
    ]
    scale = 1e-9 / gds.unit
    drawing = golden_pb2.Drawing.FromString(Path(args.drawing_in).read_bytes())
    (drawn_top,) = [c for c in drawing.cells if c.name == library.top]

    if params.unstated_via:
        d2_vias = [
            i
            for i, s in enumerate(top.geometry.shapes)
            if s.layer == "via3" and s.net == "d2"
        ]
        if len(d2_vias) < 2:
            raise ValueError(f"expected >= 2 via3 cuts on d2, found {len(d2_vias)}")
        victim = top.geometry.shapes[d2_vias[-1]]
        victim_key = _shape_key(victim)
        del top.geometry.shapes[d2_vias[-1]]
        gds_layer = layers["via3"]
        _remove_gds_rect(
            gds_top, gds_layer.layer, gds_layer.datatype, victim.rect, scale
        )
        for idx, ds in enumerate(drawn_top.geometry.shapes):
            if _shape_key(ds) == victim_key:
                del drawn_top.geometry.shapes[idx]
                break

    if params.add_second_cut:
        (x1_pl,) = [pl for pl in top.geometry.placements if pl.name == "X1"]
        (x1_cell,) = [c for c in library.cells if c.name == x1_pl.cell]
        x1_d_via2 = [
            s for s in x1_cell.geometry.shapes if s.layer == "via2" and s.net == "d"
        ]
        if len(x1_d_via2) != 1:
            raise ValueError(f"expected 1 via2 on X1.d, found {len(x1_d_via2)}")
        orig = _transform_rect(x1_d_via2[0].rect, x1_pl)
        dy = 620  # 260 nm via2 + 360 nm gf180mcuD via2 spacing
        second_cut = _rect(orig.x0, orig.y0 + dy, orig.x1, orig.y1 + dy)
        pad = _rect(
            orig.x0 - 100,
            orig.y0 - 220,
            orig.x1 + 100,
            second_cut.y1 + 220,
        )
        added = [
            cell_pb2.Shape(
                layer="via2", net="d1", rect=second_cut, source=cell_pb2.Shape.BLOCK
            ),
            cell_pb2.Shape(layer="m2", net="d1", rect=pad, source=cell_pb2.Shape.BLOCK),
            cell_pb2.Shape(layer="m3", net="d1", rect=pad, source=cell_pb2.Shape.BLOCK),
        ]
        top.geometry.shapes.extend(added)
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
