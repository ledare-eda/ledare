# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Renders a layout to a PNG image, as KLayout shows it.

Layers have the colours and patterns of the PDK's KLayout layer properties,
and every level of the hierarchy is drawn, but the marks that a block's
own fill draws over its whole box (FillMark), which would hide it. Labels,
such as pins' net names, are drawn at KLayout's default size, too small to
read unless zoomed far in.

Usage (see ledare/ledare.bzl, and "Looking at a layout" in
docs/writing_a_block.md):

    render --gds=<path> --pdk-manifest=<path> --out=<out.png>
           [--size=<pixels>] [--window=x1,y1,x2,y2] [--cell=<name>]
           [--layer-properties=<file.lyp>] [--bare]

With `bazel run`, relative paths are relative to where it was invoked.
"""

from __future__ import annotations

import argparse
import os
import sys
from collections.abc import Sequence
from pathlib import Path

import klayout.db as kdb
import klayout.lay as klay

from ledare.pdk import pdk as pdk_lib

# Space around a whole cell, as a fraction of its size.
_MARGIN = 0.03


def _user_path(path: str) -> Path:
    """`path` relative to where `bazel run` was invoked."""
    return Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."), path)


def _window(text: str) -> kdb.DBox:
    try:
        x1, y1, x2, y2 = (float(v) for v in text.split(","))
    except ValueError:
        raise argparse.ArgumentTypeError(
            f"expected x1,y1,x2,y2 in micrometers, got {text!r}"
        ) from None
    box = kdb.DBox(x1, y1, x2, y2)
    if not (box.width() > 0 and box.height() > 0):
        raise argparse.ArgumentTypeError(f"window {text!r} is empty")
    return box


def _pixels(text: str) -> int:
    size = int(text)
    if size <= 0:
        raise argparse.ArgumentTypeError(f"size must be positive, got {size}")
    return size


def _cell_names(layout: kdb.Layout) -> str:
    return ", ".join(sorted(cell.name for cell in layout.each_cell()))


def _show_pin_layers(view: klay.LayoutView, pdk: pdk_lib.Pdk) -> None:
    """Show the descriptor's pin layers, keeping every other display setting."""
    pins = {
        (layer.pin.layer, layer.pin.datatype)
        for layer in pdk.descriptor.layout.layers
        if layer.HasField("pin")
    }
    iterator = view.begin_layers()
    while not iterator.at_end():
        properties = iterator.current()
        if (properties.source_layer, properties.source_datatype) in pins:
            properties.visible = True
        iterator.next()


def _hide_fill_marks(view: klay.LayoutView, pdk: pdk_lib.Pdk) -> None:
    """Hide the marks that the block's own fill draws over its box."""
    marks = {
        (m.gds.layer, m.gds.datatype) for m in pdk.descriptor.verification.fill.marks
    }
    iterator = view.begin_layers()
    while not iterator.at_end():
        properties = iterator.current()
        if (properties.source_layer, properties.source_datatype) in marks:
            properties.visible = False
        iterator.next()


def render(
    gds: Path,
    layer_properties: Path,
    out: Path,
    size: int,
    window: kdb.DBox | None = None,
    cell: str | None = None,
    *,
    pdk: pdk_lib.Pdk | None = None,
    bare: bool = False,
) -> None:
    """Writes `out`, a PNG of `cell` (the top cell by default) of `gds`.

    The longer side of the image is `size` pixels. `window` is the region to
    show, in micrometers; by default, the whole cell with a small margin.
    With `pdk`, its descriptor's pin layers are visible even if hidden in
    `layer_properties`, and its fill's marks hidden; all other layer
    properties are retained. With `bare`, the image has the layout alone,
    without KLayout's grid and scale bar, as the GDS view's comparison with
    it reads it (ledare/view/layout).
    """
    view = klay.LayoutView()
    if bare:
        view.set_config("grid-visible", "false")
        view.set_config("grid-show-ruler", "false")
    index = view.load_layout(str(gds), True)
    cellview = view.cellview(index)
    layout = cellview.layout()
    if cell is not None:
        if layout.cell(cell) is None:
            raise ValueError(
                f"{gds} has no cell {cell!r}; its cells are {_cell_names(layout)}"
            )
        cellview.cell_name = cell
    else:
        tops = sorted(top.name for top in layout.top_cells())
        if len(tops) != 1:
            raise ValueError(
                f"{gds} has {len(tops)} top cells ({', '.join(tops)}); choose "
                "one with --cell"
            )
    view.load_layer_props(str(layer_properties))
    if pdk is not None:
        _show_pin_layers(view, pdk)
        _hide_fill_marks(view, pdk)
    view.max_hier()
    shown = cellview.cell
    extent = shown.dbbox()
    if window is None and extent.empty():
        raise ValueError(f"cell {shown.name} of {gds} is empty")
    # For choosing a window and a cell.
    print(f"{shown.name} spans {extent} um")
    children = sorted(layout.cell(c).name for c in shown.each_child_cell())
    if children:
        print(f"{shown.name} instantiates {', '.join(children)}")
    if window is None:
        box = extent.enlarged(_MARGIN * extent.width(), _MARGIN * extent.height())
    else:
        box = window
    scale = size / max(box.width(), box.height())
    width = max(1, round(box.width() * scale))
    height = max(1, round(box.height() * scale))
    out.parent.mkdir(parents=True, exist_ok=True)
    view.save_image_with_options(str(out), width, height, 0, 0, 0, box, False)


class _OnceAction(argparse.Action):
    """Rejects a flag supplied more than once (e.g. overriding a bound PDK)."""

    def __call__(
        self,
        parser: argparse.ArgumentParser,
        namespace: argparse.Namespace,
        values: str | Sequence[object] | None,
        option_string: str | None = None,
    ) -> None:
        if getattr(namespace, self.dest, None) is not None:
            parser.error(
                f"{option_string} may not be specified more than once "
                "(a PDK-bound renderer's PDK cannot be overridden)"
            )
        setattr(namespace, self.dest, values)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description=__doc__.splitlines()[0],
        allow_abbrev=False,
    )
    parser.add_argument("--gds", required=True, help="the layout")
    parser.add_argument(
        "--pdk-manifest",
        required=True,
        action=_OnceAction,
        help="compiled ledare.PdkManifest .binpb for the PDK",
    )
    parser.add_argument("--out", required=True, help="the PNG to write")
    parser.add_argument(
        "--size",
        type=_pixels,
        default=1600,
        help="length of the image's longer side, in pixels (default 1600)",
    )
    parser.add_argument(
        "--window",
        type=_window,
        help="region to show, as x1,y1,x2,y2 in micrometers (default: all)",
    )
    parser.add_argument("--cell", help="cell to show (default: the top cell)")
    parser.add_argument(
        "--layer-properties",
        help="a .lyp to show the layers by (default: the PDK's)",
    )
    parser.add_argument(
        "--bare",
        action="store_true",
        help="leave out KLayout's grid and scale bar",
    )
    args = parser.parse_args(argv)

    pdk = pdk_lib.from_manifest(_user_path(args.pdk_manifest))
    if args.layer_properties:
        properties = _user_path(args.layer_properties)
    else:
        properties = pdk_lib.layer_properties_path(pdk)
    render(
        _user_path(args.gds),
        properties,
        _user_path(args.out),
        args.size,
        args.window,
        args.cell,
        pdk=pdk,
        bare=args.bare,
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
