"""Python-authored bank: explicit physical choices, intent-selected net partners.

Ported from t3/routing-research-checkpoint. Native placement belongs to the
block; these ordinary Python helpers retain the balanced crossing relationships.
"""

from collections.abc import Mapping
from dataclasses import dataclass
from typing import Literal

from ic.ledare.layout.layout import Layout, NativeRows, Taps, Transistors
from ic.ledare.layout.routing import (
    Collector,
    Design,
    Group,
    MatchedNets,
    Routing,
    Terminal,
    TerminalPair,
    Via,
    Wire,
)

Transform = Literal["mirror_x", "mirror_y", "half_turn"]


@dataclass(frozen=True)
class AccessFeed:
    """Typed handles to a local construction; the group remains in the IR."""

    terminal: Terminal
    group: Group
    lift: Via

    def derive(
        self, d: Design, name: str, *, to: Terminal, kind: Transform
    ) -> "AccessFeed":
        relation = d.transform(
            name,
            self.group,
            kind=kind,
            attach={self.terminal: to},
            about=(self.terminal, to),
        )
        return AccessFeed(
            to, relation.counterpart(self.group), relation.counterpart(self.lift)
        )


def _crossing(
    d: Design,
    lower: TerminalPair,
    upper: TerminalPair,
    floor: Via,
    *,
    reverse_tracks: bool,
) -> tuple[Wire, Wire]:
    # One authored access; the other three share its dimensions by construction.
    access = d.access("upper.access", upper.a, layer="m2", side="down")
    lift = d.via("upper.lift", bottom="m2", top="m3")
    feed = d.wire("upper.feed", access.landing, lift, layer="m2", direction="right")
    group = d.group("upper.access_group", [access, lift, feed])
    upper_a = AccessFeed(upper.a, group, lift)
    upper_b = upper_a.derive(d, "upper.counterpart", to=upper.b, kind="mirror_x")
    lower_b = upper_a.derive(d, "lower", to=lower.b, kind="half_turn")
    lower_a = lower_b.derive(d, "lower_counterpart", to=lower.a, kind="mirror_x")

    al = d.via("crossing_a_left", bottom="m2", top="m3")
    ar = d.via("crossing_a_right", bottom="m2", top="m3")
    a = d.wire("crossing_a", al, ar, layer="m2", direction="right")
    # Fix both tracks in the native frame; wire-length compaction alone does
    # not require them to be centered between the rows.
    other = d.transform(
        "crossing_b",
        d.group("crossing_a_group", [a]),
        kind="half_turn",
        attach={},
        about=(upper.a, lower.a),
    )
    b = other.counterpart(a)
    bl = other.counterpart(ar)
    br = other.counterpart(al)
    for name, start, end in (
        ("a_lower", lower_a.lift, ar),
        ("a_upper", al, upper_a.lift),
        ("b_lower", lower_b.lift, bl),
        ("b_upper", br, upper_b.lift),
    ):
        d.wire(name, start, end, layer="m3", direction="up")
    d.order("crossing_risers", "left_to_right", [bl, al, br, ar])
    tracks = [b, a] if reverse_tracks else [a, b]
    d.order(
        "crossing_tracks", "bottom_to_top", [floor, lower_a.lift, *tracks, upper_a.lift]
    )
    return a, b


def build(
    layout: Layout,
    native: NativeRows,
    declarations: Mapping[str, Transistors | Taps],
    *,
    shield_bias: bool = True,
    swap_outputs: bool = False,
    reverse_tracks: bool = False,
) -> Routing:
    d = Design("bank")
    outputs = MatchedNets.from_schematic(layout.schematic, "outa")
    placed = {name: native.row(item) for name, item in declarations.items()}
    rail_names = ("shield_left", "shield_right", "vss") if shield_bias else ("vss",)
    rails: dict[str, list[Via]] = {n: [] for n in rail_names}
    gates: list[Via] = []
    grounds: list[Via] = []
    upper_grounds: list[Via] = []
    output_c: list[Via] = []
    output_d: list[Via] = []
    reference: Via | None = None
    upper_columns: dict[str, Via] = {}
    collectors: dict[tuple[str, str], Collector] = {}
    feeds: dict[tuple[str, str], Group] = {}
    rows = {name: d.obstacle(r.obstacle) for name, r in placed.items()}

    def gather(
        row: str, net: str, kind: Literal["gate", "sd"], side: Literal["up", "down"]
    ) -> Via:
        name = row + "." + net + "." + kind
        bundle = d.bundle(
            name + ".contacts", sources=placed[row].sources(net, kind=kind), layer="m1"
        )
        route = d.collect(name, bundle, layer="m2", side=side)
        collectors[row, net] = route
        end = d.via(name + ".column", bottom="m2", top="m3")
        feed = d.wire(name + ".feed", route.spine, end, layer="m2", direction="right")
        feeds[row, net] = d.group(name + ".group", [route, end, feed])
        return end

    # Rail feeds also ground both flanks of the bias column at all four taps.
    for i in range(4):
        name = f"tap{i}"
        contact = placed[name].rail
        assert contact is not None
        rail = d.pin(name + ".contact", source=contact.name)
        landing = d.via(name + ".landing", bottom="m1", top="m2", at=rail)
        previous = landing
        for net in rail_names:
            end = d.via(name + "." + net, bottom="m2", top="m3")
            d.wire(name + ".feed_" + net, previous, end, layer="m2", direction="right")
            rails[net].append(end)
            previous = end

    for i in range(6):
        side: Literal["up", "down"] = "down" if i % 2 == 0 else "up"
        gate = gather(f"r{i}", "ibias", "gate", side)
        gates.append(gate)
        below, above = (
            (f"tap{i // 2}", f"r{i}") if i % 2 == 0 else (f"r{i}", f"tap{i // 2 + 1}")
        )
        d.order(f"r{i}.gate_channel", "bottom_to_top", [rows[below], gate, rows[above]])

    for i in range(3):
        low, high = f"r{2 * i}", f"r{2 * i + 1}"
        ground = gather(low, "vss", "sd", "down")
        grounds.append(ground)
        d.order(f"pair{i}.ground_inside_row", "bottom_to_top", [ground, rows[high]])
        if i != 1:
            # All pairs need the same parallel ground feeds. Giving only the
            # middle pair a second feed fails the bank-wide wiring-drop rule.
            upper_grounds.append(gather(high, "vss", "sd", "up"))
            a = gather(low, "outd" if i == 0 else "outc", "sd", "up")
            b = gather(high, "outc" if i == 0 else "outd", "sd", "down")
            output_c.append(b if i == 0 else a)
            output_d.append(a if i == 0 else b)
            d.order(f"pair{i}.channel", "bottom_to_top", [rows[low], a, b, rows[high]])
            # Each row's ground collector runs over the row, beside the
            # output's on the row's edge, which a row, on its own layers,
            # doesn't keep a spacing from it: their spines' order does.
            low_out, high_out = ("outd", "outc") if i == 0 else ("outc", "outd")
            d.order(
                f"pair{i}.low_sides",
                "bottom_to_top",
                [collectors[low, "vss"].spine, collectors[low, low_out].spine],
            )
            d.order(
                f"pair{i}.high_sides",
                "bottom_to_top",
                [collectors[high, high_out].spine, collectors[high, "vss"].spine],
            )
        else:
            bias = gather(low, "ibias", "sd", "down")
            reference = bias
            # Balance the conductors surrounding the crossing, not just its
            # own lengths and vias. Without these reflected collectors the
            # outputs differ in their capacitance to both ibias and vss.
            upper_bias = d.bundle(
                "upper_bias",
                sources=placed[high].sources("ibias", kind="sd"),
                layer="m1",
            )
            bottom_bias = collectors[low, "ibias"].bundle
            frame = (bottom_bias.middle, upper_bias.middle)
            for net, column in (("ibias", bias), ("vss", ground)):
                source = collectors[low, net].bundle
                target = (
                    upper_bias
                    if net == "ibias"
                    else d.bundle(
                        "upper_" + net,
                        sources=placed[high].sources(net, kind="sd"),
                        layer="m1",
                    )
                )
                relation = d.transform(
                    "upper_" + net + "_collector",
                    feeds[low, net],
                    kind="mirror_y",
                    attach=dict(zip(source.contacts, target.contacts, strict=True)),
                    about=frame,
                )
                end = relation.counterpart(column)
                upper_columns[net] = end
            upper_grounds.append(upper_columns["vss"])
            d.order("reference_inside_row", "bottom_to_top", [ground, bias, rows[high]])
            lower = outputs.terminals(
                d, "lower_outputs", layout, row=declarations[low], kind="sd"
            )
            upper = outputs.terminals(
                d, "upper_outputs", layout, row=declarations[high], kind="sd"
            )
            a, b = _crossing(d, lower, upper, bias, reverse_tracks=reverse_tracks)
            d.export("outa_port", outputs.a, a)
            d.export("outb_port", outputs.b, b)

    for i in range(3):
        low, high = f"r{2 * i}", f"r{2 * i + 1}"
        for net in ("vss", "ibias" if i == 1 else "outd"):
            bottom = d.bundle(
                low + "." + net + ".join",
                sources=placed[low].sources(net, kind="sd"),
                layer="m1",
            )
            top = d.bundle(
                high + "." + net + ".join",
                sources=placed[high].sources(net, kind="sd"),
                layer="m1",
            )
            if net == "vss":
                for k, (a, b) in enumerate(
                    zip(bottom.contacts, top.contacts, strict=True)
                ):
                    d.wire(f"pair{i}.vss.join{k}", a, b, layer="m1", direction="up")
            else:
                a = (
                    collectors[low, net].taps[len(bottom.contacts) // 2]
                    if i == 0
                    else bottom.middle
                )
                b = (
                    collectors[high, net].taps[len(top.contacts) // 2]
                    if i == 2
                    else top.middle
                )
                d.wire(f"pair{i}.{net}.join", a, b, layer="m1", direction="up")

    # Each list is a chosen bottom-to-top chain of actual attachment objects.
    assert reference is not None
    columns = {
        "ibias": [*gates[:3], reference, upper_columns["ibias"], *gates[3:]],
        "vss": [
            rails["vss"][0],
            grounds[0],
            upper_grounds[0],
            rails["vss"][1],
            grounds[1],
            upper_grounds[1],
            rails["vss"][2],
            grounds[2],
            upper_grounds[2],
            rails["vss"][3],
        ],
        "outc": output_c,
        "outd": output_d,
    }
    if shield_bias:
        columns["shield_left"] = rails["shield_left"]
        columns["shield_right"] = rails["shield_right"]
    for net, points in columns.items():
        for i, (bottom, top) in enumerate(zip(points, points[1:])):
            wire = d.wire(f"{net}.trunk{i}", bottom, top, layer="m3", direction="up")
            if i == 0 and not net.startswith("shield"):
                d.export(net + "_port", net, wire)
    outer = (output_d[0], output_c[0]) if swap_outputs else (output_c[0], output_d[0])
    d.order(
        "column_order",
        "left_to_right",
        [
            rows["r0"],
            *([rails["shield_left"][0]] if shield_bias else []),
            gates[0],
            *([rails["shield_right"][0]] if shield_bias else []),
            rails["vss"][0],
            *outer,
        ],
    )
    return d.finish()
