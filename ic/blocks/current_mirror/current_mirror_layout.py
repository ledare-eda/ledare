"""Interleaved current mirror, routed from its picture."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Literal

from ic.blocks.current_mirror.current_mirror import current_mirror
from ic.blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParams
from ic.blocks.current_mirror.current_mirror_picture import routing
from ic.ledare.layout.layout import Layout, LayoutError, NativeRows, layout, row, tap
from ic.ledare.layout.routing import DrawnGraph, Routing
from ic.ledare.layout.routing.pictures import draw, expand


@dataclass(frozen=True)
class MirrorRouting:
    """Native placement and retained routing for inspection and regression tests."""

    native: NativeRows
    routing: Routing
    drawn: DrawnGraph


def place_mirror(layout: Layout, *, dummies: int = 0) -> NativeRows:
    """The M2/M1/M2 row over its tap; the 2 um channel holds the output."""
    return layout.place_rows(
        row("M2 M1 M2", name="mirror", sd="down", dummies=dummies),
        tap("vss", name="ground"),
        gaps=[2000],
    )


def draw_mirror(
    layout: Layout, *, layer: Literal["m2", "m3"] = "m2", dummies: int = 0
) -> MirrorRouting:
    """Draw the mirror from its picture (current_mirror_picture.py), with its
    output on ``layer``, using the schematic's sizes.

    M2's total finger count must split evenly between its two places. Native
    row validation reports invalid splits and devices too small for contacts.
    The 2 um channel reserves space for the output collector on both PDKs.
    Optional dummies are supported only when native diffusion ties their gates
    to VSS; routing isolated dummy gates is outside this construction.
    """
    native = place_mirror(layout, dummies=dummies)
    devices = native.row(native.rows[0].declaration)
    if devices.sources("vss", kind="gate"):
        raise LayoutError(
            "current mirror: separate dummy gate contacts need additional routing; "
            "use dummies=0"
        )
    expansion = expand(routing(layer), native, name="mirror")
    drawn = draw(layout, expansion, native)
    return MirrorRouting(native, expansion.routing, drawn.lowered)


@layout(schematic=current_mirror)
def current_mirror_layout(p: CurrentMirrorParams, layout: Layout) -> None:
    """Keep both device centroids in the middle; route from the picture."""
    draw_mirror(layout)


@layout(schematic=current_mirror)
def automatic_current_mirror_layout(p: CurrentMirrorParams, layout: Layout) -> None:
    """Previous automatic construction, retained for reproducible comparisons."""
    layout.rows("M2 M1 M2", tap("vss"))
