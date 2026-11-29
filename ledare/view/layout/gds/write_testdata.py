# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes the GDS view's test files with gdstk, as Ledare's layouts are
written: units of 1 nm (decisions/layout_library.md, "GDS files are written
in 1 nm units") and a fixed timestamp.

- hierarchy.gds: a leaf with a rectangle, a triangle and a label; a top that
  places it as it is, turned, and as an array, with a rectangle, a path and
  a label of its own; and a structure that nothing places, a second top.
- square.gds: one structure, a 10 µm square on layer 1/0, a 2 µm square on
  layer 2/0 inside it and a label on layer 3/0 at its centre, whose places
  the script's tests read.
- transforms.gds: an array of a 1 by 0.5 µm unit, reflected, magnified and
  turned; and on layer 2/0 a 4 µm square with a triangle inside it, wound
  the other way.
- array.gds: an array of 7,500 by 7,500 placements of a 1 µm square.
- labels.gds: an array of 3 by 3 placements of a structure of a label
  alone, whose box has no size at any zoom.
- turned.gds: a 4 by 2 µm rectangle on layer 2/0, placed turned by 30
  degrees.
- klayout_sky130A.gds, klayout_gf180mcuD.gds and klayout_look.gds: what
  the view is compared with KLayout's render on, each over a background
  from (-0.3, -0.3) to (18.7, 18.7) µm, which a 400 by 400 view fits at 20
  pixels a µm with the origin at (16, 384), whole periods of every
  stipple: rectangles on several of the PDK's layers, overlapping, a shape
  turned by 30 degrees, a boundary or a frame of a line style and a label;
  klayout_look.gds for testdata/compare.lyp, with its transparent layer;
  klayout_frames.gds and klayout_pan.gds for testdata/frames.lyp, frames
  of widths 1, 3 and 5 pixels, solid and in line styles, one that starts
  with a gap, and a frame a pixel wide that a rectangle and a turned shape
  share; klayout_pan.gds's are hollow, which the view's comparison pans.

With --deep, it writes instead a chain of structures, each placing the one
before it, as deep as it is asked, the leaf first, which the build writes
for the script's tests.

Usage:

    bazel run //ledare/view/layout/gds:write_testdata -- \
        $PWD/ledare/view/layout/gds/testdata
    write_testdata --deep <file.gds> <depth>
"""

import datetime
import math
import pathlib
import sys

import gdstk


def hierarchy() -> gdstk.Library:
    """A leaf placed three ways by a top, and a second top."""
    leaf = gdstk.Cell("leaf")
    leaf.add(gdstk.rectangle((0, 0), (1, 0.5), layer=1, datatype=0))
    leaf.add(gdstk.Polygon([(0, 1), (1, 1), (0, 2)], layer=2, datatype=0))
    leaf.add(gdstk.Label("a", (0.5, 0.25), anchor="o", layer=3, texttype=0))

    top = gdstk.Cell("top")
    top.add(gdstk.rectangle((-1, -1), (4, 0), layer=2, datatype=0))
    top.add(gdstk.Reference(leaf, (0, 1)))
    top.add(gdstk.Reference(leaf, (6, 0), rotation=math.pi / 2))
    top.add(gdstk.Reference(leaf, (0, 4), columns=2, rows=3, spacing=(2, 3)))
    top.add(
        gdstk.FlexPath(
            [(-1, 14), (3, 14), (3, 16)], 0.2, simple_path=True, layer=4, datatype=0
        )
    )
    top.add(gdstk.Label("top", (0, 0), anchor="sw", layer=3, texttype=0))

    orphan = gdstk.Cell("orphan")
    orphan.add(gdstk.rectangle((20, 0), (21, 1), layer=5, datatype=7))

    result = gdstk.Library("hierarchy", unit=1e-6, precision=1e-9)
    result.add(leaf, top, orphan)
    return result


def square() -> gdstk.Library:
    """One structure: two squares and a label."""
    cell = gdstk.Cell("square")
    cell.add(gdstk.rectangle((0, 0), (10, 10), layer=1, datatype=0))
    cell.add(gdstk.rectangle((2, 2), (4, 4), layer=2, datatype=0))
    cell.add(gdstk.Label("pin", (5, 5), anchor="o", layer=3, texttype=0))
    result = gdstk.Library("square", unit=1e-6, precision=1e-9)
    result.add(cell)
    return result


def transforms() -> gdstk.Library:
    """An array reflected, magnified and turned, and overlapping shapes."""
    unit = gdstk.Cell("unit")
    unit.add(gdstk.rectangle((0, 0), (1, 0.5), layer=1, datatype=0))
    top = gdstk.Cell("transformed")
    top.add(
        gdstk.Reference(
            unit,
            (10, 10),
            rotation=math.pi / 2,
            magnification=2,
            x_reflection=True,
            columns=2,
            rows=2,
            spacing=(3, 2),
        )
    )
    top.add(gdstk.rectangle((0, 0), (4, 4), layer=2, datatype=0))
    # Counterclockwise, where rect() winds the other way on the screen.
    top.add(gdstk.Polygon([(1, 1), (3, 1), (2, 3)], layer=2, datatype=0))
    result = gdstk.Library("transforms", unit=1e-6, precision=1e-9)
    result.add(unit, top)
    return result


def array() -> gdstk.Library:
    """An array of 7,500 by 7,500 squares, 2 µm apart."""
    unit = gdstk.Cell("unit")
    unit.add(gdstk.rectangle((0, 0), (1, 1), layer=1, datatype=0))
    top = gdstk.Cell("array")
    top.add(gdstk.Reference(unit, (0, 0), columns=7500, rows=7500, spacing=(2, 2)))
    result = gdstk.Library("array", unit=1e-6, precision=1e-9)
    result.add(unit, top)
    return result


def labels() -> gdstk.Library:
    """An array of a label alone, 5 µm apart."""
    pin = gdstk.Cell("pin")
    pin.add(gdstk.Label("p", (0, 0), layer=3, texttype=0))
    top = gdstk.Cell("pins")
    top.add(gdstk.Reference(pin, (0, 0), columns=3, rows=3, spacing=(5, 5)))
    result = gdstk.Library("labels", unit=1e-6, precision=1e-9)
    result.add(pin, top)
    return result


def turned() -> gdstk.Library:
    """A rectangle placed turned by 30 degrees."""
    unit = gdstk.Cell("unit")
    unit.add(gdstk.rectangle((0, 0), (4, 2), layer=2, datatype=0))
    top = gdstk.Cell("turned")
    top.add(gdstk.Reference(unit, (0, 0), rotation=math.pi / 6))
    result = gdstk.Library("turned", unit=1e-6, precision=1e-9)
    result.add(unit, top)
    return result


def comparison(name: str, layers: dict[str, tuple[int, int]]) -> gdstk.Library:
    """A file for the comparison with KLayout's render: `layers` names the
    background, the four layers of rectangles that overlap, the turned
    shape's, the boundary's (in the look's, framed in a line style), and
    the label's."""
    cell = gdstk.Cell("compare")

    def box(role: str, corner: tuple[float, float], other: tuple[float, float]) -> None:
        layer, datatype = layers[role]
        cell.add(gdstk.rectangle(corner, other, layer=layer, datatype=datatype))

    box("background", (-0.3, -0.3), (18.7, 18.7))
    box("first", (1, 1), (8, 6))
    box("second", (3, 0), (4, 9))
    box("third", (6, 4), (12, 10))
    box("fourth", (9, 2), (16, 8))
    box("boundary", (0.5, 11), (8, 17.5))
    layer, datatype = layers["turned"]
    turned = gdstk.rectangle((10, 12), (16, 15), layer=layer, datatype=datatype)
    turned.rotate(math.pi / 6, (13, 13.5))
    cell.add(turned)
    layer, texttype = layers["label"]
    cell.add(gdstk.Label("vdd", (14, 17), layer=layer, texttype=texttype))
    result = gdstk.Library(name, unit=1e-6, precision=1e-9)
    result.add(cell)
    return result


def deep(depth: int) -> gdstk.Library:
    """A chain of `depth` placements of a 1 µm square, the leaf first."""
    result = gdstk.Library("deep", unit=1e-6, precision=1e-9)
    below = gdstk.Cell("level0")
    below.add(gdstk.rectangle((0, 0), (1, 1), layer=1, datatype=0))
    result.add(below)
    for level in range(1, depth + 1):
        cell = gdstk.Cell(f"level{level}")
        cell.add(gdstk.Reference(below, (0, 0)))
        result.add(cell)
        below = cell
    return result


def main() -> None:
    """Writes the files into the directory that the first argument names,
    or with --deep, the chain into the file that it names."""
    if sys.argv[1] == "--deep":
        deep(int(sys.argv[3])).write_gds(
            sys.argv[2], timestamp=datetime.datetime(2000, 1, 1)
        )
        return
    directory = pathlib.Path(sys.argv[1])
    for name, library in [
        ("hierarchy", hierarchy()),
        ("square", square()),
        ("transforms", transforms()),
        ("array", array()),
        ("labels", labels()),
        ("turned", turned()),
        (
            "klayout_sky130A",
            comparison(
                "klayout_sky130A",
                {
                    "background": (64, 20),  # nwell.drawing
                    "first": (65, 20),  # diff.drawing
                    "second": (66, 20),  # poly.drawing
                    "third": (67, 20),  # li1.drawing
                    "fourth": (68, 20),  # met1.drawing
                    "turned": (69, 20),  # met2.drawing
                    "boundary": (235, 4),  # prBoundary.boundary
                    "label": (68, 5),  # met1.label
                },
            ),
        ),
        (
            "klayout_gf180mcuD",
            comparison(
                "klayout_gf180mcuD",
                {
                    "background": (21, 0),  # Nwell
                    "first": (22, 0),  # COMP
                    "second": (30, 0),  # Poly2
                    "third": (34, 0),  # Metal1
                    "fourth": (36, 0),  # Metal2
                    "turned": (42, 0),  # Metal3
                    "boundary": (32, 0),  # Nplus
                    "label": (42, 10),  # Metal3_Label
                },
            ),
        ),
        (
            "klayout_look",
            comparison(
                "klayout_look",
                {
                    "background": (5, 0),  # not in compare.lyp: hidden
                    "first": (1, 0),
                    "second": (1, 0),
                    "third": (2, 0),  # transparent, over 1/0
                    "fourth": (1, 0),
                    "turned": (3, 0),
                    "boundary": (3, 0),
                    "label": (4, 0),
                },
            ),
        ),
        (
            "klayout_frames",
            comparison(
                "klayout_frames",
                {
                    "background": (5, 0),  # not in frames.lyp: hidden
                    "first": (1, 0),  # 3 pixels, solid, in a stipple
                    "second": (9, 0),  # 5 pixels, solid
                    "third": (6, 0),  # a pixel, solid, with the turned shape
                    "fourth": (2, 0),  # 5 pixels, dashed
                    "turned": (6, 0),
                    "boundary": (8, 0),  # 3 pixels, dashed
                    "label": (4, 0),
                },
            ),
        ),
        (
            "klayout_pan",
            comparison(
                "klayout_pan",
                {
                    "background": (5, 0),
                    "first": (3, 0),  # a pixel, dashed, a gap first
                    "second": (7, 0),  # a pixel, dashed
                    "third": (6, 0),
                    "fourth": (7, 0),
                    "turned": (7, 0),
                    "boundary": (3, 0),
                    "label": (4, 0),
                },
            ),
        ),
    ]:
        library.write_gds(
            directory / f"{name}.gds", timestamp=datetime.datetime(2000, 1, 1)
        )


if __name__ == "__main__":
    main()
