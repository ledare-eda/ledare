# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes cells.gds, the GDS that the gds crate's tests read and write back:
every kind of element that gdstk writes, as Ledare's layouts and their fill
use them, and the records that a reader is likeliest to get wrong.

- a boundary, a rectangle and a path, on layers and datatypes of their own;
- a polygon of 8,200 points, more than one XY record holds, which gdstk
  writes as several, warning that not every reader reads it;
- a boundary with properties;
- labels, one turned, magnified and mirrored;
- a reference turned, magnified and mirrored, and an array of references;
- units of 1 nm, as Ledare writes (decisions/layout_library.md, "GDS files
  are written in 1 nm units"), and a fixed timestamp, as Ledare writes.

Usage:

    bazel run //ledare/layout/gds:write_cells -- \
        $PWD/ledare/layout/gds/testdata/cells.gds
"""

import datetime
import math
import sys

import gdstk


def library() -> gdstk.Library:
    """The cells: a leaf, and a top that places it."""
    leaf = gdstk.Cell("leaf")
    leaf.add(gdstk.rectangle((0, 0), (1.5, 0.5), layer=68, datatype=20))
    leaf.add(gdstk.Polygon([(0, 1), (1, 1), (1, 2), (0.5, 2.5)], layer=66, datatype=20))
    leaf.add(
        gdstk.FlexPath(
            [(0, 3), (2, 3), (2, 4)], 0.2, simple_path=True, layer=67, datatype=20
        )
    )
    many = 8200
    leaf.add(
        gdstk.Polygon(
            [
                (
                    5 + 2 * math.cos(2 * math.pi * k / many),
                    5 + 2 * math.sin(2 * math.pi * k / many),
                )
                for k in range(many)
            ],
            layer=69,
            datatype=20,
        )
    )
    marked = gdstk.rectangle((3, 0), (4, 1), layer=81, datatype=4)
    marked.set_gds_property(1, "vdd")
    leaf.add(marked)
    leaf.add(gdstk.Label("vdd", (3.5, 0.5), layer=68, texttype=5))
    leaf.add(
        gdstk.Label(
            "out",
            (1, 1),
            anchor="sw",
            rotation=math.pi / 2,
            magnification=2,
            x_reflection=True,
            layer=68,
            texttype=16,
        )
    )

    top = gdstk.Cell("top")
    top.add(
        gdstk.Reference(
            leaf, (10, 0), rotation=math.pi / 2, magnification=2, x_reflection=True
        )
    )
    top.add(gdstk.Reference(leaf, (20, 0), columns=3, rows=2, spacing=(8, 9)))
    top.add(gdstk.rectangle((-1, -1), (40, 30), layer=235, datatype=4))

    result = gdstk.Library("cells", unit=1e-6, precision=1e-9)
    result.add(leaf, top)
    return result


def main() -> None:
    """Writes the library to the path that the first argument names."""
    library().write_gds(
        sys.argv[1], max_points=0, timestamp=datetime.datetime(2000, 1, 1)
    )


if __name__ == "__main__":
    main()
