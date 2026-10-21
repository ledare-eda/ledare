"""OTA routing with native bundles, collectors and reflected groups."""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass, replace
from typing import Literal

from ic.blocks.ota.ota import ota
from ic.blocks.ota.ota_pb2 import OtaParams
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    columns_from_proto,
    layout,
    row,
    tap,
)
from ic.ledare.layout.routing import Design, DrawnGraph, Junction, Routing, Via, lower

Output = Literal["trunk", "branch", "m4"]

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


def build_routing(native: NativeRows, *, output: Output = "trunk") -> Routing:
    """Author the complete routing without changing the native placement.

    The nominal row topology has single input/load gate bars, one bias drain
    and gate, two tail drains, and an odd number of pair-source contacts. Selectors reject
    other topologies rather than silently leaving their extra contacts open.
    """
    if output not in ("trunk", "branch", "m4"):
        raise LayoutError(f"unknown OTA output construction: {output!r}")
    rows = {r.declaration.name: r for r in native.rows}
    d = Design("ota")
    pair_drains = d.bundle(
        "pair_drains", sources=rows["pair"].sources("x", kind="sd"), layer="m1"
    )
    pair_outputs = d.bundle(
        "pair_outputs", sources=rows["pair"].sources("out", kind="sd"), layer="m1"
    )
    load_drains = d.bundle(
        "load_drains", sources=rows["load"].sources("x", kind="sd"), layer="m1"
    )
    load_outputs = d.bundle(
        "load_outputs", sources=rows["load"].sources("out", kind="sd"), layer="m1"
    )
    pair_sources = d.bundle(
        "pair_sources", sources=rows["pair"].sources("tail", kind="sd"), layer="m1"
    )
    tail_drains = d.bundle(
        "tail_drains", sources=rows["bias"].sources("tail", kind="sd"), layer="m1"
    )
    load_gates = d.bundle(
        "load_gates", sources=rows["load"].sources("x", kind="gate"), layer="m1"
    )
    bias_drains = d.bundle(
        "bias_drains", sources=rows["bias"].sources("ibias", kind="sd"), layer="m1"
    )
    bias_gates = d.bundle(
        "bias_gates", sources=rows["bias"].sources("ibias", kind="gate"), layer="m1"
    )
    input_gates = d.bundle(
        "input_gates", sources=rows["pair"].sources("inp", kind="gate"), layer="m1"
    )
    mirror_gates = d.bundle(
        "mirror_gates", sources=rows["pair"].sources("inn", kind="gate"), layer="m1"
    )

    # Supply/body connections terminate on native tap rails.
    for name, net, side in (("bias", "vss", "down"), ("load", "vdd", "up")):
        sources = d.bundle(
            net + "_sources", sources=rows[name].sources(net, kind="sd"), layer="m1"
        )
        for i, pin in enumerate(sources.contacts):
            rail = rows[net].rail
            assert rail is not None
            end = d.pin(f"{net}.rail{i}", source=rail.name)
            wire = d.wire(f"{net}.strap{i}", pin, end, layer="m1", direction=side)
            if i == 0:
                d.export(net + ".port", net, wire)

    pair_x = d.collect(
        "pair_x",
        pair_drains,
        layer="m2",
        side="up",
        spine=pair_drains.last,
        spine_layer="m3",
    )
    load_x = d.collect(
        "load_x",
        load_drains,
        layer="m2",
        side="up",
        spine=load_drains.last,
        spine_layer="m3",
    )
    drain = d.wire("drain", pair_x.spine, load_x.spine, layer="m3", direction="up")
    common = d.group("drain_side", [pair_x, load_x, drain])
    attachments = {
        **dict(zip(pair_drains.contacts, reversed(pair_outputs.contacts), strict=True)),
        **dict(zip(load_drains.contacts, reversed(load_outputs.contacts), strict=True)),
    }
    out = d.transform(
        "output_side",
        common,
        kind="mirror_x",
        attach=attachments,
        about=(pair_drains.first, pair_outputs.last),
    )

    # The diode connection and output access are outside the reflected group.
    load_gate = d.access("load_gate", load_gates.only, layer="m2", side="down")
    diode_wire = d.wire(
        "diode_connection",
        pair_x.spine,
        load_gate.landing,
        layer="m2",
        direction="right",
    )
    bias_tail = d.collect(
        "bias_tail",
        tail_drains,
        layer="m2",
        side="down",
        spine=(tail_drains.first, tail_drains.last),
        spine_layer="m3",
    )
    pair_tail = d.collect(
        "pair_tail",
        pair_sources,
        layer="m2",
        side="up",
        spine=pair_sources.middle,
        spine_layer="m3",
    )
    tail = d.wire("tail", bias_tail.spine, pair_tail.spine, layer="m3", direction="up")
    bias = d.wire(
        "bias_diode", bias_drains.only, bias_gates.only, layer="m1", direction="up"
    )
    d.export("bias_port", "ibias", bias)

    input_left = d.collect("input_left", input_gates, layer="m2", side="down")
    tip = d.junction("input_tip", layer="m2")
    input_wire = d.wire(
        "input_wire", tip, input_left.spine, layer="m2", direction="right"
    )
    input_group = d.group("input_group", [input_left, input_wire])
    input_right = d.transform(
        "input_right",
        input_group,
        kind="mirror_x",
        attach={input_gates.only: mirror_gates.only},
        about=(input_gates.only, mirror_gates.only),
    )
    d.export("inp_port", "inp", input_wire)
    d.export("inn_port", "inn", input_right.counterpart(input_wire))

    if output == "trunk":
        output_wire = out.counterpart(drain)
    else:
        output_tap = out.counterpart(pair_x.spine)
        start: Junction | Via = output_tap
        layer: Literal["m3", "m4"] = "m3"
        if output == "m4":
            layer = "m4"
            start = d.via("output_lift", bottom="m3", top="m4")
            d.order("output_landing", "left_to_right", [out.counterpart(drain), start])
            d.wire("output_escape", output_tap, start, layer="m3", direction="right")
        end = d.junction("output_tip", layer=layer)
        output_wire = d.wire(
            "output_branch", start, end, layer=layer, direction="right"
        )
    d.export("out_port", "out", output_wire)

    d.order("columns", "left_to_right", [drain, tail, out.counterpart(drain)])
    ground = rows["vss"].rail
    supply = rows["vdd"].rail
    assert ground is not None and supply is not None
    rail_bottom = d.obstacle(ground.obstacle)
    rail_top = d.obstacle(supply.obstacle)
    d.order("bias_tracks", "bottom_to_top", [rail_bottom, bias_tail.spine])
    d.order("load_tracks", "bottom_to_top", [load_x.spine, rail_top])
    pair_region = d.obstacle(rows["pair"].obstacle)
    bias_region = d.obstacle(rows["bias"].obstacle)
    d.order(
        "input_channel", "bottom_to_top", [bias_region, input_left.spine, pair_region]
    )
    d.order("pair_tracks", "bottom_to_top", [pair_tail.spine, diode_wire])
    return d.finish()


def draw_ota(
    p: OtaParams,
    layout: Layout,
    *,
    output: Output = "trunk",
    export_ports: bool = True,
) -> OtaRouting:
    """Draw the construction, optionally leaving its port anchors unexported.

    The normal OTA adds full-height columns to these anchors for hierarchical
    composition; the output experiments export the selected local segments.
    """
    for name, value in (
        ("pair_columns", p.pair_columns),
        ("load_columns", p.load_columns),
    ):
        if value and columns_from_proto(value) != "any":
            raise LayoutError(
                f"{name} CLEAR requires the low-offset OTA's grouped quads; "
                "the authored OTA has plain rows"
            )
    native = place_ota(layout, gaps=p.routing_gaps_nm or DEFAULT_GAPS_NM)
    routing = build_routing(native, output=output)
    graph = routing.graph()
    if not export_ports:
        graph = replace(graph, exports=())
    drawn = lower(layout, graph, native.pins, native.objects)
    return OtaRouting(native, routing, drawn)


@layout(schematic=ota)
def ota_trunk_layout(p: OtaParams, layout: Layout) -> None:
    """Export the reflected M3 drain trunk as the output."""
    draw_ota(p, layout)


@layout(schematic=ota)
def ota_branch_layout(p: OtaParams, layout: Layout) -> None:
    """Export an asymmetric M3 branch from the reflected drain network."""
    draw_ota(p, layout, output="branch")


@layout(schematic=ota)
def ota_m4_layout(p: OtaParams, layout: Layout) -> None:
    """Lift the output branch through an explicit M3/M4 via."""
    draw_ota(p, layout, output="m4")
