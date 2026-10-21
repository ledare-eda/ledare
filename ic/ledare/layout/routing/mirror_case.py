"""A complete authored current mirror using public native row placement.

This is an integration specimen, not the block's default layout. Placement
reserves one explicit channel; the routing program cannot resize that channel.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Literal

from ic.blocks.current_mirror.current_mirror import current_mirror
from ic.blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParams
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.layout import Layout, NativeRows, row, tap
from ic.ledare.layout.routing import Design, DrawnGraph, Routing, lower
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Block


@dataclass(frozen=True)
class Case:
    block: Block
    cell: Cell
    native: NativeRows
    routing: Routing
    drawn: DrawnGraph


def build(pdk: Pdk, *, layer: Literal["m2", "m3"] = "m2", dummies: int = 0) -> Case:
    params = CurrentMirrorParams(fingers=2, ratio=2)
    params.w.um = 4
    params.l.um = 1
    block = current_mirror(params, pdk)
    layout = Layout(block, pdk)
    mirror = row("M2 M1 M2", name="mirror", sd="down", dummies=dummies)
    ground = tap("vss", name="ground")
    native = layout.place_rows(mirror, ground, gaps=[2000])
    devices = native.row(mirror)
    rail = native.row(ground).rail
    assert rail is not None

    d = Design("mirror")
    drains = d.bundle("drains", sources=devices.sources("iout", kind="sd"), layer="m1")
    diode = d.bundle("diode", sources=devices.sources("iin", kind="sd"), layer="m1")
    gates = d.bundle("gates", sources=devices.sources("iin", kind="gate"), layer="m1")
    sources = d.bundle("sources", sources=devices.sources("vss", kind="sd"), layer="m1")

    # The primitive gate bar already joins all three finger groups. Its
    # reference drain sits below it; the two output drains flank that drain.
    diode_wire = d.wire(
        "diode_wire", diode.only, gates.only, layer="m1", direction="up"
    )
    d.export("input_port", "iin", diode_wire)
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
    return Case(block, layout.finish(), native, routing, drawn)
