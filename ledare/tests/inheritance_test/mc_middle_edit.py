# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Layout edit for `mc_middle`:
- `add_worse_via1`: adds a 2-cut `via1` tab in the middle cell connected to
  `X1`'s `d1` Metal1 pin with 60 nm `m2` enclosure (worse than `mc_leaf`'s
  80 nm, while leaving `X1`'s cell unchanged). Additive parent geometry in GDS
  cannot physically shrink metal enclosure around an unchanged child cell's
  existing cut (shrinking requires editing the child cell, which changes its
  fingerprint), so this exercises a parent-added worse cut on `X1:M1`'s net
  across 3 levels while unit tests in `inheritance_tests.rs`, `judge_tests.rs`,
  and `signoff_tests.rs` exercise exact same-cut `WorseThanChild` and its
  child-figure message;
- `disagree_gds_only`: leaves `cells.binpb` and `drawing.binpb` unchanged (so
  `X1`'s cell fingerprint still matches `mc_leaf` and `matched_cuts` inherits
  `X1:M1: via1` at 80 nm) and adds a wider `m2` rectangle (160 nm y-enclosure)
  in GDS ONLY over the transformed coordinates of `X1`'s existing `mc_leaf`
  `d1` `via1` cuts so KLayout's `V1.4iii` sees no violation at `X1`'s inherited
  cuts while Ledare's `matched_cuts` still records 80 nm < 120 nm in
  `matched_cut_guidelines`.
"""

from __future__ import annotations

import argparse
from pathlib import Path

import gdstk

from ledare.layout import cell_pb2, golden_pb2
from ledare.layout.gds import TIMESTAMP
from ledare.pdk import pdk_pb2
from ledare.tests.inheritance_test.inheritance_pb2 import MatchedMiddleParameters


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


def _cell_bbox_in_top(
    library: cell_pb2.Library, pl: cell_pb2.Placement
) -> cell_pb2.Rect:
    (cell,) = [c for c in library.cells if c.name == pl.cell]
    return _transform_rect(_bbox(cell.geometry), pl)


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

    params = MatchedMiddleParameters.FromString(Path(args.parameters_file).read_bytes())
    if not params.add_worse_via1 and not params.disagree_gds_only:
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
    top_bb = _bbox(top.geometry)
    x1_bb = _cell_bbox_in_top(library, x1_pl)
    whole_x0 = min(top_bb.x0, x1_bb.x0)

    gds = gdstk.read_gds(args.gds_in)
    (gds_top,) = [
        c for c in gds.cells if isinstance(c, gdstk.Cell) and c.name == library.top
    ]
    scale = 1e-9 / gds.unit

    cells_added: list[cell_pb2.Shape] = []
    gds_added: list[tuple[str, cell_pb2.Rect]] = []

    if params.add_worse_via1:
        d1_m1 = [
            _transform_rect(s.rect, x1_pl)
            for s in x1_cell.geometry.shapes
            if s.layer == "m1" and s.net == "d1"
        ]
        anchor = min(d1_m1, key=lambda r: r.x0)
        cy = ((anchor.y0 + anchor.y1) // 2 // pdk.grid_nm) * pdk.grid_nm
        # Place tab cleanly to the left of both top_bb and X1's bbox (including
        # mc_leaf's own left tab!).
        pad_x1 = whole_x0 - 600
        pad_x0 = pad_x1 - 1320
        c1 = _rect(pad_x0 + 220, cy - 130, pad_x0 + 480, cy + 130)
        c2 = _rect(pad_x0 + 840, cy - 130, pad_x0 + 1100, cy + 130)
        m1_pad = _rect(pad_x0, cy - 290, pad_x1, cy + 290)
        m1_bridge = _rect(pad_x1 - 100, cy - 140, anchor.x0 + 200, cy + 140)
        # 220 nm x-endcaps (no DMF.5) and 60 nm y-enclosure -> 0.060 um (< mc_leaf's 0.080 um!).
        m2_pad = _rect(c1.x0 - 220, c1.y0 - 60, c2.x1 + 220, c2.y1 + 60)
        for layer_name, r in (
            ("m1", m1_pad),
            ("m1", m1_bridge),
            ("via1", c1),
            ("via1", c2),
            ("m2", m2_pad),
        ):
            cells_added.append(
                cell_pb2.Shape(
                    layer=layer_name, net="d1", rect=r, source=cell_pb2.Shape.BLOCK
                )
            )
            gds_added.append((layer_name, r))

    if params.disagree_gds_only:
        # Widen m2 in GDS ONLY over X1's existing inherited mc_leaf d1 via1 cuts
        # (added by mc_leaf_edit.py with source=BLOCK), leaving cells.binpb and
        # drawing.binpb untouched so X1 stays verified and inherited.
        x1_d1_via1 = [
            _transform_rect(s.rect, x1_pl)
            for s in x1_cell.geometry.shapes
            if s.layer == "via1" and s.net == "d1" and s.source == cell_pb2.Shape.BLOCK
        ]
        if len(x1_d1_via1) != 2:
            raise ValueError(
                f"expected 2 inherited mc_leaf d1 via1 cuts in X1, got {len(x1_d1_via1)}"
            )
        m2_gds = _rect(
            min(r.x0 for r in x1_d1_via1) - 220,
            min(r.y0 for r in x1_d1_via1) - 160,
            max(r.x1 for r in x1_d1_via1) + 220,
            max(r.y1 for r in x1_d1_via1) + 160,
        )
        gds_added.append(("m2", m2_gds))

    for layer_name, r in gds_added:
        gds_layer = layers[layer_name]
        gds_top.add(
            gdstk.rectangle(
                (r.x0 * scale, r.y0 * scale),
                (r.x1 * scale, r.y1 * scale),
                layer=gds_layer.layer,
                datatype=gds_layer.datatype,
            )
        )
    gds.write_gds(args.gds, timestamp=TIMESTAMP)

    if cells_added:
        drawing = golden_pb2.Drawing.FromString(Path(args.drawing_in).read_bytes())
        (drawn_top,) = [c for c in drawing.cells if c.name == library.top]
        top.geometry.shapes.extend(cells_added)
        for shape in cells_added:
            cs = cell_pb2.Shape()
            cs.CopyFrom(shape)
            cs.ClearField("source")
            drawn_top.geometry.shapes.append(cs)
        drawn_top.geometry.shapes.sort(key=_shape_key)
        drawing.bbox.CopyFrom(_bbox(top.geometry))
        Path(args.drawing).write_bytes(drawing.SerializeToString(deterministic=True))
        Path(args.cells).write_bytes(library.SerializeToString(deterministic=True))
    else:
        Path(args.drawing).write_bytes(Path(args.drawing_in).read_bytes())
        Path(args.cells).write_bytes(Path(args.cells_in).read_bytes())


if __name__ == "__main__":
    main()
