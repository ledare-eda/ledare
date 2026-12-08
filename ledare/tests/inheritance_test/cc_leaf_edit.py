# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Layout edit for `cc_leaf`: removes the interior drain contacts of `d`,
leaving the two outermost contacts so `d: diff` fails `contact_coverage`
cleanly with no `redundant_cuts` or DRC/LVS violations."""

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


def _remove_interior_contacts(
    top: cell_pb2.Cell,
    drawn_top: cell_pb2.Cell,
    gds_top: gdstk.Cell,
    gds_layer: pdk_pb2.GdsLayer,
    scale: float,
    net: str,
) -> None:
    contacts = [
        (i, s)
        for i, s in enumerate(top.geometry.shapes)
        if s.layer == "contact" and s.net == net
    ]
    contacts.sort(key=lambda pair: (pair[1].rect.y0, pair[1].rect.x0))
    if len(contacts) < 3:
        raise ValueError(f"expected >= 3 contacts on {net}, found {len(contacts)}")
    # Keep only the bottom-most and top-most contacts, removing all interior ones.
    victims = contacts[1:-1]
    victim_keys = [_shape_key(s) for _, s in victims]
    for _, shape in victims:
        _remove_gds_rect(
            gds_top, gds_layer.layer, gds_layer.datatype, shape.rect, scale
        )
    for idx in sorted((i for i, _ in victims), reverse=True):
        del top.geometry.shapes[idx]
    for key in victim_keys:
        for idx, ds in enumerate(drawn_top.geometry.shapes):
            if _shape_key(ds) == key:
                del drawn_top.geometry.shapes[idx]
                break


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
    gds = gdstk.read_gds(args.gds_in)
    (gds_top,) = [
        c for c in gds.cells if isinstance(c, gdstk.Cell) and c.name == library.top
    ]
    scale = 1e-9 / gds.unit
    drawing = golden_pb2.Drawing.FromString(Path(args.drawing_in).read_bytes())
    (drawn_top,) = [c for c in drawing.cells if c.name == library.top]

    _remove_interior_contacts(top, drawn_top, gds_top, layers["contact"], scale, "d")

    drawing.bbox.CopyFrom(_bbox(top.geometry))
    gds.write_gds(args.gds, timestamp=TIMESTAMP)
    Path(args.drawing).write_bytes(drawing.SerializeToString(deterministic=True))
    Path(args.cells).write_bytes(library.SerializeToString(deterministic=True))


if __name__ == "__main__":
    main()
