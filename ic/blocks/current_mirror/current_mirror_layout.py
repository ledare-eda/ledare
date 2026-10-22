"""Interleaved current mirror with explicitly authored native-metal routing."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Literal

from ic.blocks.current_mirror.current_mirror import current_mirror
from ic.blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParams
from ic.ledare.layout.layout import Layout, LayoutError, NativeRows, layout, row, tap
from ic.ledare.layout.routing import Design, DrawnGraph, Point, Routing, lower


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
    """Draw the complete M2/M1/M2 construction using the schematic's sizes.

    M2's total finger count must split evenly between its two places. Native
    row validation reports invalid splits and devices too small for contacts.
    The 2 um channel reserves space for the output collector on both PDKs.
    Optional dummies are supported only when native diffusion ties their gates
    to VSS; routing isolated dummy gates is outside this construction.
    """
    native = place_mirror(layout, dummies=dummies)
    mirror, ground = (r.declaration for r in native.rows)
    devices = native.row(mirror)
    if devices.sources("vss", kind="gate"):
        raise LayoutError(
            "authored mirror: separate dummy gate contacts need additional routing; "
            "use dummies=0"
        )
    rail = native.row(ground).rail
    assert rail is not None

    d = Design("mirror")
    drains = d.bundle("drains", sources=devices.sources("iout", kind="sd"), layer="m1")
    diode = d.bundle("diode", sources=devices.sources("iin", kind="sd"), layer="m1")
    sources = d.bundle("sources", sources=devices.sources("vss", kind="sd"), layer="m1")

    # Even finger groups share one native gate bar; odd groups can leave
    # separate bars. Join every bar and reference drain in physical x order.
    # Coincident contacts share a point rather than a zero-length wire.
    gates = d.bundle("gates", sources=devices.sources("iin", kind="gate"), layer="m1")
    input_points: dict[int, Point] = {
        native.pins[gate.source].rect.cx: gate for gate in gates.contacts
    }
    for i, contact in enumerate(diode.contacts):
        x = native.pins[contact.source].rect.cx
        if x not in input_points:
            input_points[x] = d.junction(f"diode.join{i}", layer="m1")
        wire = d.wire(
            f"diode.strap{i}", contact, input_points[x], layer="m1", direction="up"
        )
        if i == 0:
            d.export("input_port", "iin", wire)
    points = [point for _, point in sorted(input_points.items())]
    for i, (left, right) in enumerate(zip(points, points[1:])):
        d.wire(f"diode.bus{i}", left, right, layer="m1", direction="right")
    output = d.collect("output", drains, layer=layer, side="down")
    d.export("output_port", "iout", output.wires[0])
    for i, source in enumerate(sources.contacts):
        landing = d.pin(f"supply.rail{i}", source=rail.name)
        strap = d.wire(
            f"supply.strap{i}", source, landing, layer="m1", direction="down"
        )
        if i == 0:
            d.export("ground_port", "vss", strap)
    rail_region = d.obstacle(rail.obstacle)
    device_region = d.obstacle(devices.obstacle)
    d.order(
        "output_channel", "bottom_to_top", [rail_region, output.spine, device_region]
    )
    routing = d.finish()
    drawn = lower(layout, routing.graph(), native.pins, native.objects)
    return MirrorRouting(native, routing, drawn)


@layout(schematic=current_mirror)
def current_mirror_layout(p: CurrentMirrorParams, layout: Layout) -> None:
    """Keep both device centroids in the middle; route with native M1 and M2."""
    draw_mirror(layout)


@layout(schematic=current_mirror)
def automatic_current_mirror_layout(p: CurrentMirrorParams, layout: Layout) -> None:
    """Previous automatic construction, retained for reproducible comparisons."""
    layout.rows("M2 M1 M2", tap("vss"))
