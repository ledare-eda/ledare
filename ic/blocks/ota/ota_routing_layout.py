"""The OTA's rows and its routing, drawn from its picture."""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass, replace

from ic.blocks.ota.ota import ota
from ic.blocks.ota.ota_pb2 import OtaParams
from ic.blocks.ota.ota_picture import SYMMETRY, TECHNIQUES, Output, routing
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    columns_from_proto,
    layout,
    row,
    tap,
)
from ic.ledare.layout.routing import DrawnGraph, Routing
from ic.ledare.layout.routing.pictures import Stated, draw, expand

DEFAULT_GAPS_NM = (600, 1000, 1200, 600)


@dataclass(frozen=True)
class OtaRouting:
    """Native geometry and retained routing available to inspection tools."""

    native: NativeRows
    routing: Routing
    drawn: DrawnGraph


def place_ota(layout: Layout, *, gaps: Sequence[int] = DEFAULT_GAPS_NM) -> NativeRows:
    """Place the row picture with explicit routing-channel reserves."""
    return layout.place_rows(
        tap("vdd", name="vdd"),
        row("M3 | M4", name="load", sd="up"),
        row("M1 | M2", name="pair", sd="up"),
        row("M5 M6 | M6 M5", name="bias", sd="down"),
        tap("vss", name="vss"),
        gaps=gaps,
    )


def draw_ota(
    p: OtaParams,
    layout: Layout,
    *,
    output: Output = "trunk",
    export_ports: bool = True,
    techniques: Sequence[Stated] = (),
) -> OtaRouting:
    """Draw the OTA from its picture (ota_picture.py), optionally leaving its
    port anchors unexported, with `techniques`, the picture's statements
    that the caller's layout keeps (`TECHNIQUES`).

    The normal OTA adds full-height columns to these anchors for hierarchical
    composition, which cross the load and the pair, so it can't state them
    kept clear; the output experiments export the selected local segments,
    and state them.
    """
    for name, value in (
        ("pair_columns", p.pair_columns),
        ("load_columns", p.load_columns),
    ):
        if value and columns_from_proto(value) != "any":
            raise LayoutError(
                f"{name} CLEAR requires the low-offset OTA's grouped quads; "
                "the drawn OTA has plain rows"
            )
    native = place_ota(layout, gaps=p.routing_gaps_nm or DEFAULT_GAPS_NM)
    expansion = expand(
        routing(output),
        native,
        name="ota",
        symmetry=[SYMMETRY],
        techniques=techniques,
    )
    lowered = expansion
    if not export_ports:
        lowered = replace(expansion, graph=replace(expansion.graph, exports=()))
    drawn = draw(layout, lowered, native)
    return OtaRouting(native, expansion.routing, drawn.lowered)


@layout(schematic=ota)
def ota_trunk_layout(p: OtaParams, layout: Layout) -> None:
    """Export the reflected M3 drain trunk as the output."""
    draw_ota(p, layout, techniques=TECHNIQUES)


@layout(schematic=ota)
def ota_branch_layout(p: OtaParams, layout: Layout) -> None:
    """Export an asymmetric M3 branch from the reflected drain network."""
    draw_ota(p, layout, output="branch", techniques=TECHNIQUES)


@layout(schematic=ota)
def ota_m4_layout(p: OtaParams, layout: Layout) -> None:
    """Lift the output branch through an explicit M3/M4 via."""
    draw_ota(p, layout, output="m4", techniques=TECHNIQUES)
