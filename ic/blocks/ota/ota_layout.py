"""Layout generator for the five-transistor OTA."""

from __future__ import annotations

from ic.blocks.ota.ota import ota
from ic.blocks.ota.ota_pb2 import OtaParams
from ic.ledare.layout.layout import Layout, LayoutError, columns_from_proto, layout, tap


@layout(schematic=ota)
def ota_layout(p: OtaParams, layout: Layout) -> None:
    """The input pair and the load, the schematic's mirrored pairs, in
    mirror image about a vertical axis, so that the two sides' nets have
    the same parasitics, the load above the pair in the well of the
    supply's tap, and below the pair the tail and the bias transistor,
    centred on the axis, the bias transistor's halves sharing their drain
    on it. The load's gates are x on both sides, so x and the output have
    no single mirror image, and the rows route them as they come: the
    transistors are mirror images, and so are those nets' columns and
    tracks, as twins, x's column over the whole height of the cell as the
    output's pin is, so that the inputs have the same beside them on both
    sides.

    The pair and the load are rows of their own, in no group, so this
    layout refuses `pair_columns` and `load_columns` set to CLEAR, which
    only the low-offset OTA's layout draws (see README.md, "Keeping
    columns off the quads"), rather than draw the same rows for them.
    """
    for name, value in (
        ("pair_columns", p.pair_columns),
        ("load_columns", p.load_columns),
    ):
        if value and columns_from_proto(value) != "any":
            raise LayoutError(
                f"{name} is {columns_from_proto(value).upper()}, which this "
                "layout doesn't draw: its pair and load are rows in no group, "
                "and only the low-offset OTA's layout keeps its quads' columns "
                "clear; leave it unset, or ANY"
            )
    layout.rows(
        tap("vdd"),
        "M3 | M4",
        "M1 | M2",
        "M5 M6 | M6 M5",
        tap("vss"),
    )
