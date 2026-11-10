"""Complete native-row specimen with optional intent-assisted terminal selection."""

from dataclasses import dataclass

from ic.ledare import units
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.layout import Layout, NativeRows, row, tap
from ic.ledare.layout.routing import Design, DrawnGraph, MatchedNets, Routing
from ic.ledare.layout.routing.lowering import apply_lowering
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import ParasiticSymmetry, Symmetric
from ic.ledare.schematic.schematic import Block, Netlist, ground, inp, out


def schematic(pdk: Pdk, *, fingers: int = 2) -> Block:
    n = Netlist()
    device = pdk.device_class("core").nmos(
        w=units.um(4), l=units.um(1), fingers=fingers
    )
    n.add("M1", device, d="outa", g="ina", s="vss", b="vss")
    n.add("M2", device, d="outb", g="inb", s="vss", b="vss")
    n.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())
    return n.build(
        "assisted_pair",
        [inp("ina"), inp("inb"), out("outa"), out("outb"), ground("vss")],
    )


@dataclass(frozen=True)
class Case:
    block: Block
    cell: Cell
    native: NativeRows
    routing: Routing
    drawn: DrawnGraph


def build(pdk: Pdk, *, assisted: bool = True, reverse: bool = False) -> Case:
    block = schematic(pdk)
    layout = Layout(block, pdk)
    devices = row("M1 | M2", name="devices", sd="down")
    ground_row = tap("vss", name="ground")
    native = layout.place_rows(devices, ground_row, gaps=[2000])
    placed = native.row(devices)
    rail = native.row(ground_row).rail
    assert rail is not None
    d = Design("assisted_pair")
    device_bound = d.obstacle(placed.obstacle)
    rail_bound = d.obstacle(rail.obstacle)
    for name, net, mate, kind, side in (
        ("inputs", "ina", "inb", "gate", "up"),
        ("outputs", "outa", "outb", "sd", "down"),
    ):
        if reverse:
            net, mate = mate, net
        if assisted:
            pair = MatchedNets.from_schematic(block, net)
            terminals = pair.terminals(d, name, layout, row=devices, kind=kind)
            a, b = terminals.a, terminals.b
        else:
            contacts = [
                c
                for c in placed.contacts
                if c.kind == kind and c.shape.net in (net, mate)
            ]
            bundle = d.bundle(name, sources=[c.name for c in contacts], layer="m1")
            by_net = {native.pins[t.source].net: t for t in bundle.contacts}
            a, b = by_net[net], by_net[mate]
        access = d.access(name + ".first", a, layer="m2", side=side)
        second = d.transform(
            name + ".second", access, kind="mirror_x", attach={a: b}, about=(a, b)
        )
        for i, landing in enumerate(
            (access.landing, second.counterpart(access.landing))
        ):
            d.order(
                f"{name}.channel{i}",
                "bottom_to_top",
                [device_bound, landing]
                if side == "up"
                else [rail_bound, landing, device_bound],
            )
        d.export(name + ".a_port", net, access.wire)
        d.export(name + ".b_port", mate, second.counterpart(access.wire))
    sources = d.bundle("sources", sources=placed.sources("vss", kind="sd"), layer="m1")
    for i, source in enumerate(sources.contacts):
        landing = d.pin(f"ground.rail{i}", source=rail.name)
        strap = d.wire(
            f"ground.strap{i}", source, landing, layer="m1", direction="down"
        )
        if i == 0:
            d.export("ground_port", "vss", strap)
    routing = d.finish()
    drawn = apply_lowering(
        layout, routing.graph(), native.pins, native.objects, native.object_layers
    )
    return Case(block, layout.finish(), native, routing, drawn)
