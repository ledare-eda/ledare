"""The double tail's layout: its two stages' rows, routed from their pictures,
and the authored construction that the pictures draw, kept beside them as the
authored routing API's example of routes that depend on the parameters.

Both place the same rows (`place_double_tail`): the latch stage at the top,
its tail M11 at the ends of the PMOS latch's row, then the NMOS latch and the
switches; below the ground's tap row, the input pair with its tail M0
between its halves, and the precharge switches.

The pictures: LATCH and INPUT are the two stages, stacked, so that their
columns line up and the inter-stage trunks F and G continue from one into
the other. FEEDBACK is the m4 crossing of the latch's feedback, drawn over
the latch's lines `high` and `low`: where its vias meet the latch's, they
stack. outp crosses on `low` to its gates' spine P, and outn on `high` to
N; each also runs on the other line from its trunk, turning at T and U, and
on to an end at nothing (◦), which the crossing's half turn holds, so that
each output's m4 passes under its own side's clkb riser on both lines.

Columns: V and W the vdd trunks, O and Q the outputs' trunks, F and G the
inter-stage trunks, K and L the clkb risers to the m3 bar above latch_p, N
and P the latch's gates' spines, T and U the m4 turns.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Literal

from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParams
from ic.ledare.layout.layout import Layout, NativeRows, layout, row, tap
from ic.ledare.layout.routing import (
    Bundle,
    Collector,
    Design,
    DrawnGraph,
    MatchedNets,
    Point,
    Routing,
    Terminal,
    Via,
    Wire,
    lower,
)
from ic.ledare.layout.routing.pictures import (
    Drawn,
    Picture,
    draw,
    expand,
    half_turn,
    mirror_x,
    overlay,
    parse,
    stack,
)

LATCH = """
            V  O  F                       K  N                     P  L                       G  Q  W
vdd_top     •━━━━━━━━[•─────────────────────────────── vdd ───────────────────────────────•]━━━━━━━━•
            ║                             ╔═══════════@clkb═══════════╗                             ║
latch_p     ║        [ vdd.sd↑            ║                           ║                    ]        ║  # M11 M9 | M10 M11
            ║  •━━━━━[━━━━━━━━━━━━━━━━━━━━║━•━outp.sd↑     outn.sd↑━•━║━━━━━━━━━━━━━━━━━━━━]━━━━━•  ║
            ║  ║     [  tail2.sd↑ ━━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━ tail2.sd↑  ]     ║  ║
            ║  ║     [                    ║  outn.g           outp.g  ║                    ]     ║  ║
            ║  ║                  clkb.g↓ •     │               │     • clkb.g↓                  ║  ║
high        ║  ║                             •━━•               •━━•                             ║  ║
            ║  ║                             ║                     ║                             ║  ║
low         ║  ║                  outn.g↑ •━━•                     •━━• outp.g↑                  ║  ║
            ║  ║@ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━• fn.g↑   fp.g↑ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━• @║  ║
latch_n     ║  •━━║━━[━━━━━━━━━•━━━━━━ outp.sd↓                   outn.sd↓ ━━━━━━•━━━━━━━━━]━━║━━•  ║  # M7 M5 | M6 M8
            ║     ║  [ vss.sd↓                                                             ]  ║     ║
vss         ║     ║  [ ─────────────────────────────── vss ─────────────────────────────── ]  ║     ║
"""

INPUT = """
            V     F                                                                           G     W
            ║     ║                                                                           ║     ║
input       ║     •━━[━━━━•━━━━━━━ fn.sd↑          vss.sd↑ @vss         fp.sd↑ ━━━━━━━•━━━━]━━•     ║  # M1 M0 | M0 M2
            ║     ║  [  tail1.sd↑ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ tail1.sd↑  ]  ║     ║@
            ║     ║  [                                clk.g                                ]  ║     ║
            ║     ║    @inp ━━━━━━━━• inp.g↓            │@clk        inn.g↓ •━━━━━━━━ @inn    ║     ║
precharge   ║     ║  [                                clk.g                                ]  ║     ║  # M3 | M4
            ║     •━━[━━━━━━━━━━━━━━━━━━━━━━━━━• fn.sd↓   fp.sd↓ •━━━━━━━━━━━━━━━━━━━━━━━━━]━━•     ║
            ║        [ vdd.sd↓                                                             ]        ║
vdd_bottom  •━━━━━━━━[•─────────────────────────────── vdd ───────────────────────────────•]━━━━━━━━•
"""

FEEDBACK = """
               O                       T     N                     P     U                       Q
high           •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┳┅◦   •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┳┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•
               ║                       ┇                                 ┇                       ║
low            •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┻┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•   ◦┅┻┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•
"""

# The two sides are mirror images. The crossing, between `high` and `low`,
# is its own image turned half a turn, which holds its ends at nothing as
# each other's images, so that each output's m4 passes under its own side's
# clkb riser on both lines (README.md, "The picture's crossing").
SYMMETRY = (
    mirror_x(fn="fp", inp="inn", outp="outn", V="W", O="Q", F="G", K="L", N="P"),
    half_turn(outp="outn", O="Q", N="P", within=("high", "low")),
)


def routing() -> Picture:
    """The stages stacked, with the feedback's crossing over them."""
    return overlay(
        parse(stack(LATCH, INPUT)), parse(FEEDBACK, horizontal="m4", vertical="m3")
    )


def place_double_tail(layout: Layout) -> NativeRows:
    """The two stages' rows, with explicit channel gaps, which both layouts
    route."""
    # Native-envelope gaps, top to bottom: upper supply, latch feedback,
    # lower output collectors, integrating nodes/tail, input pins, precharge.
    gaps = {
        "gf180mcuD": (1450, 2060, 840, 1450, 840, 840),
        "sky130A": (1060, 1520, 600, 1060, 600, 600),
    }[layout.pdk.name]
    return layout.place_rows(
        tap("vdd", name="vdd_top"),
        row("M11 M9 | M10 M11", name="latch_p", sd="up"),
        row("M7 M5 | M6 M8", name="latch_n", sd="down"),
        tap("vss", name="vss"),
        row("M1 M0 | M0 M2", name="input", sd="up"),
        row("M3 | M4", name="precharge", sd="down"),
        tap("vdd", name="vdd_bottom"),
        gaps=gaps,
    )


def draw_double_tail(p: DoubleTailParams, layout: Layout) -> Drawn:
    """Place the rows and route them from the pictures."""
    native = place_double_tail(layout)
    expansion = expand(routing(), native, name="double_tail", symmetry=SYMMETRY)
    return draw(layout, expansion, native)


@layout(schematic=double_tail)
def double_tail_layout(p: DoubleTailParams, layout: Layout) -> None:
    """The two stages' rows in mirror image about a vertical axis, routed
    from LATCH and INPUT stacked, with FEEDBACK's crossing over them."""
    draw_double_tail(p, layout)


# The authored construction, which the pictures were drawn from: flanking
# m3 inter-stage trunks, outer m3 output trunks, and local m3 spines of the
# latch's gates joined across the latch by two m4 tracks, which turn between
# the clkb risers and the spines. The clock's complement joins over the PMOS
# row on m3. Some of its routes depend on the parameters: a supply via
# beside the rail's outer strap, or beyond the rail on an m1 extension where
# the rail is too narrow, which a picture can't choose yet
# (proposals/routing_pictures.md, gap 17); the feedback branches between the
# gates, or from the axis side where that lane closes; and one ground joint
# for straps of both stages at one x.


def _feed(
    d: Design,
    name: str,
    bundle: Bundle,
    side: Literal["up", "down"],
    direction: Literal["left", "right"],
) -> tuple[Collector, Via, Wire]:
    collector = d.collect(name + ".collect", bundle, layer="m2", side=side)
    end = d.via(name + ".column", bottom="m2", top="m3")
    wire = d.wire(
        name + ".feed",
        collector.taps[0] if direction == "left" else collector.taps[-1],
        end,
        layer="m2",
        direction=direction,
    )
    return collector, end, wire


@dataclass(frozen=True)
class OutputDrains:
    """Handles used by the crossing and its neighboring routes.

    This is a block-local Python record. Its wires, groups and reflection
    remain individually named in the routing IR.
    """

    ports: tuple[Wire, Wire]
    crossing_ends: tuple[Point, Point]
    lower_feed: Wire
    upper_collector: Collector
    outer_taps: tuple[Via, Via]
    turns: tuple[Wire, Wire]


def _output_drains(
    d: Design, drains_left: list[Bundle], drains_right: list[Bundle]
) -> OutputDrains:
    """Outer m3 trunks, each feeding both m4 heights on its side.

    The construction deliberately forms a same-net loop: an m3 trunk outside
    and an m4 turn inside. The caller chooses its lane and connects the two
    central crossbars.
    """
    nd, ncol, nf = _feed(d, "outp_n", drains_left[0], "down", "left")
    pd, pcol, pf = _feed(d, "outp_p", drains_left[1], "up", "left")
    output_tap = d.via("outp_feedback", bottom="m3", top="m4")
    out0 = d.wire("outp_lower", ncol, output_tap, layer="m3", direction="up")
    output_high = d.via("outp_high", bottom="m3", top="m4")
    outer_middle = d.wire(
        "outp_middle", output_tap, output_high, layer="m3", direction="up"
    )
    outer_upper = d.wire("outp_upper", output_high, pcol, layer="m3", direction="up")
    turn_low = d.junction("turn_low", layer="m4")
    turn_high = d.junction("turn_high", layer="m4")
    outer_low = d.wire("outer_low", output_tap, turn_low, layer="m4", direction="right")
    outer_high = d.wire(
        "outer_high", output_high, turn_high, layer="m4", direction="right"
    )
    turn = d.wire("turn", turn_low, turn_high, layer="m4", direction="up")
    drains = d.group(
        "outp_drains",
        [nd, nf, pd, pf, out0, outer_middle, outer_upper, outer_low, outer_high, turn],
    )
    outn = d.transform(
        "outn_drains",
        drains,
        kind="mirror_x",
        attach={
            a: b
            for aa, bb in zip(drains_left, drains_right, strict=True)
            for a, b in zip(aa.contacts, reversed(bb.contacts), strict=True)
        },
        about=(drains_left[1].first, drains_right[1].last),
    )
    # The collectors are paired; the two crossing branches choose distinct heights.
    return OutputDrains(
        ports=(out0, outn.counterpart(out0)),
        crossing_ends=(turn_low, outn.counterpart(turn_high)),
        lower_feed=nf,
        upper_collector=pd,
        outer_taps=(output_tap, outn.counterpart(output_high)),
        turns=(turn, outn.counterpart(turn)),
    )


def _routing(layout: Layout, native: NativeRows) -> Routing:
    d = Design("double_tail")
    placed = {r.declaration.name: r for r in native.rows}
    rows = {name: d.obstacle(r.obstacle) for name, r in placed.items()}

    def contacts(
        name: str, row: str, net: str, kind: Literal["sd", "gate"] = "sd"
    ) -> Bundle:
        return d.bundle(name, sources=placed[row].sources(net, kind=kind), layer="m1")

    supply_straps: dict[str, list[Wire]] = {}
    ground_center = d.pin("ground_center", source="vss.rail")
    ground_rails: dict[int, Terminal] = {0: ground_center}
    supply_rails: dict[str, list[Terminal]] = {}
    # Body rails and diffusion supplies are joined directly on M1.
    for row_name, net, tap_name, side in (
        ("precharge", "vdd", "vdd_bottom", "down"),
        ("input", "vss", "vss", "up"),
        ("latch_n", "vss", "vss", "down"),
        ("latch_p", "vdd", "vdd_top", "up"),
    ):
        bundle = contacts(row_name + ".supply", row_name, net)
        supply_straps[row_name] = []
        supply_rails[row_name] = []
        for i, terminal in enumerate(bundle.contacts):
            x = native.pins[terminal.source].rect.cx
            if net == "vss" and x in ground_rails:
                rail = ground_rails[x]
            else:
                rail = d.pin(f"{row_name}.rail{i}", source=tap_name + ".rail")
                if net == "vss":
                    # Opposite straps at the same x meet at one explicit joint.
                    ground_rails[x] = rail
            supply_rails[row_name].append(rail)
            wire = d.wire(
                f"{row_name}.supply{i}", terminal, rail, layer="m1", direction=side
            )
            supply_straps[row_name].append(wire)
            if row_name == "input" and i == 0:
                d.export("vss_port", net, wire)

    tail1 = d.collect(
        "tail1", contacts("tail1_contacts", "input", "tail1"), layer="m2", side="up"
    )
    tail2 = d.collect(
        "tail2", contacts("tail2_contacts", "latch_p", "tail2"), layer="m2", side="up"
    )
    clk_low = contacts("clk_precharge", "precharge", "clk", "gate").only
    clk_high = contacts("clk_input", "input", "clk", "gate").only
    clk = d.wire("clk", clk_low, clk_high, layer="m1", direction="up")
    d.export("clk_port", "clk", clk)

    inputs = MatchedNets.from_schematic(layout.schematic, "inp")
    input_pins = inputs.terminals(
        d, "inputs", layout, row=placed["input"].declaration, kind="gate"
    )
    input_left = d.access("input_left", input_pins.a, layer="m2", side="down")
    input_tip = d.junction("input_tip", layer="m2")
    input_wire = d.wire(
        "input_wire", input_tip, input_left.landing, layer="m2", direction="right"
    )
    input_group = d.group("input_group", [input_left, input_wire])
    input_right = d.transform(
        "input_right",
        input_group,
        kind="mirror_x",
        attach={input_pins.a: input_pins.b},
        about=(input_pins.a, input_pins.b),
    )
    d.export("inp_port", inputs.a, input_wire)
    d.export("inn_port", inputs.b, input_right.counterpart(input_wire))

    # Each integrating node branches to the precharge, input pair and latch switch.
    stages = MatchedNets.from_schematic(layout.schematic, "fn")
    left = [
        contacts("fn_" + row, row, stages.a, kind)
        for row, kind in (("precharge", "sd"), ("input", "sd"), ("latch_n", "gate"))
    ]
    right = [
        contacts("fp_" + row, row, stages.b, kind)
        for row, kind in (("precharge", "sd"), ("input", "sd"), ("latch_n", "gate"))
    ]
    precharge, pc, pc_feed = _feed(d, "fn_precharge", left[0], "down", "left")
    integration, pair, pair_feed = _feed(d, "fn_input", left[1], "up", "left")
    switch, sw, sw_feed = _feed(d, "fn_switch", left[2], "up", "left")
    fn0 = d.wire("fn_lower", pc, pair, layer="m3", direction="up")
    fn1 = d.wire("fn_upper", pair, sw, layer="m3", direction="up")
    fn_group = d.group(
        "fn_group",
        [precharge, pc_feed, integration, pair_feed, switch, sw_feed, fn0, fn1],
    )
    fp = d.transform(
        "fp_group",
        fn_group,
        kind="mirror_x",
        attach={
            a: b
            for aa, bb in zip(left, right, strict=True)
            for a, b in zip(aa.contacts, reversed(bb.contacts), strict=True)
        },
        about=(left[0].only, right[0].only),
    )

    # Output drains have reflected local collectors and an outer M3 trunk.
    outputs = MatchedNets.from_schematic(layout.schematic, "outp")
    drains_left = [
        contacts("outp_" + row, row, outputs.a) for row in ("latch_n", "latch_p")
    ]
    drains_right = [
        contacts("outn_" + row, row, outputs.b) for row in ("latch_n", "latch_p")
    ]
    drains = _output_drains(d, drains_left, drains_right)

    lower_gates = outputs.terminals(
        d, "lower_feedback", layout, row=placed["latch_n"].declaration, kind="gate"
    )
    upper_gates = outputs.terminals(
        d, "upper_feedback", layout, row=placed["latch_p"].declaration, kind="gate"
    )
    low = d.access("feedback_low", lower_gates.a, layer="m2", side="up")
    high = d.access("feedback_high", upper_gates.a, layer="m2", side="down")
    low_end = d.junction("feedback_low_end", layer="m3")
    low_lift = d.via("feedback_low_lift", bottom="m2", top="m3", at=low_end)
    high_end = d.junction("feedback_high_end", layer="m3")
    high_lift = d.via("feedback_high_lift", bottom="m2", top="m3", at=high_end)
    feed_width = (
        -(-layout.tech.width("m2") // (2 * layout.tech.grid)) * 2 * layout.tech.grid
    )
    feed_length = layout.tech.snap_up(
        max(layout.tech.grid, -(-layout.tech.area("m2") // feed_width) - feed_width)
    )
    between_gates = (
        native.pins[lower_gates.a.source].rect.cx
        - native.pins[upper_gates.a.source].rect.cx
        >= 2 * feed_length
    )
    low_feed = d.wire(
        "feedback_low_feed", low_lift, low.landing, layer="m2", direction="right"
    )
    high_feed = d.wire(
        "feedback_high_feed",
        high.landing if between_gates else high_lift,
        high_lift if between_gates else high.landing,
        layer="m2",
        direction="right",
    )
    gate_spine = d.wire("feedback_spine", low_end, high_end, layer="m3", direction="up")
    gates = d.group("outp_gates", [low, high, low_feed, high_feed, gate_spine])
    gate_n = d.transform(
        "outn_gates",
        gates,
        kind="mirror_x",
        attach={lower_gates.a: lower_gates.b, upper_gates.a: upper_gates.b},
        about=(lower_gates.a, lower_gates.b),
    )
    gate_p_cross = d.via("gate_p_cross", bottom="m3", top="m4", at=low_end)
    gate_n_cross = d.via(
        "gate_n_cross", bottom="m3", top="m4", at=gate_n.counterpart(high_end)
    )
    cross_p = d.wire(
        "cross_p",
        drains.crossing_ends[0],
        gate_p_cross,
        layer="m4",
        direction="right",
    )
    cross_n = d.wire(
        "cross_n",
        gate_n_cross,
        drains.crossing_ends[1],
        layer="m4",
        direction="right",
    )
    d.order(
        "central_turns",
        "left_to_right",
        [
            drains.outer_taps[0],
            drains.turns[0],
            gate_n_cross,
            gate_p_cross,
            drains.turns[1],
            drains.outer_taps[1],
        ],
    )
    d.export("outp_port", outputs.a, drains.ports[0])
    d.export("outn_port", outputs.b, drains.ports[1])

    # The two complementary-clock gates connect above the PMOS row, leaving
    # the feedback channel to the differential signals.
    clocks = contacts("clkb_gates", "latch_p", "clkb", "gate")
    clock_ends = []
    for i, terminal in enumerate(clocks.contacts):
        access = d.access(f"clkb_access{i}", terminal, layer="m3", side="down")
        d.order(f"clkb_access_order{i}", "bottom_to_top", [low_feed, access.landing])
        # Both complementary-clock gates leave the gate side; tail2 leaves the opposite side.
        # State the via-pad separation too, including for wider PMOS rows.
        for j, supply_tap in enumerate(tail2.taps):
            d.order(
                f"clkb_tail2_order{i}_{j}",
                "bottom_to_top",
                [access.landing, supply_tap],
            )
        d.order(
            f"clkb_access_lane{i}",
            "left_to_right",
            [access.landing, gate_n.counterpart(high_lift)]
            if i == 0
            else [high_lift, access.landing],
        )
        end = d.junction(f"clkb_top{i}", layer="m3")
        d.wire(f"clkb_rise{i}", access.landing, end, layer="m3", direction="up")
        d.order(
            f"turn_clock_lane{i}",
            "left_to_right",
            [end, drains.turns[0]] if i == 0 else [drains.turns[1], end],
        )
        clock_ends.append(end)
    clkb = d.wire("clkb", clock_ends[0], clock_ends[1], layer="m3", direction="right")
    d.export("clkb_port", "clkb", clkb)
    d.order("clkb_above_pmos", "bottom_to_top", [rows["latch_p"], clkb])

    # Each supply column has a mirror image: the pair of them is reflected.
    supply_ends = []
    supply_mates: dict[Terminal, Terminal] = {}
    supply_parts = []
    half_wire = -(-layout.tech.width("m1") // (2 * layout.tech.grid)) * layout.tech.grid
    cut = layout.tech.cut_between("m1", "m2")
    # The M1 pad's end enclosure runs vertically; its x extent uses sides.
    pad_width = cut.size_nm + 2 * layout.tech.enclosure("m1", cut.name).sides
    if pad_width < layout.tech.width("m1"):
        pad_width += (
            2
            * layout.tech.grid
            * -(-(layout.tech.width("m1") - pad_width) // (2 * layout.tech.grid))
        )
    for name in ("vdd_bottom", "vdd_top"):
        adjacent = "precharge" if name == "vdd_bottom" else "latch_p"
        last = supply_straps[adjacent][-1].start
        assert isinstance(last, Terminal)
        last_x = native.pins[last.source].rect.cx
        required_right = last_x + half_wire + layout.tech.space("m1") + pad_width
        separate = required_right <= native.pins[name + ".rail"].rect.x1
        if separate:
            pin = d.pin(name + ".contact", source=name + ".rail")
            mate = d.pin(pin.name + ".mate", source=pin.source)
        else:
            # A narrow rail has no lane beyond its outer diffusion strap.
            # Extend M1 from that joint, then lift outside the native rail.
            pin = supply_rails[adjacent][-1]
            mate = supply_rails[adjacent][0]
        supply_mates[pin] = mate
        landing = d.via(
            name + ".landing", bottom="m1", top="m2", at=pin if separate else None
        )
        d.order(
            name + ".rail_landing",
            "left_to_right",
            [supply_straps[adjacent][-1], landing],
        )
        if not separate:
            supply_parts.append(
                d.wire(
                    name + ".rail_extension",
                    pin,
                    landing,
                    layer="m1",
                    direction="right",
                )
            )
        end = d.via(name + ".column", bottom="m2", top="m3")
        supply_feed = d.wire(
            name + ".feed", landing, end, layer="m2", direction="right"
        )
        supply_parts.extend((landing, end, supply_feed))
        supply_ends.append(end)
    supply = d.wire("vdd", *supply_ends, layer="m3", direction="up")
    d.export("vdd_port", "vdd", supply)
    supply_group = d.group("supply_group", [*supply_parts, supply])
    d.transform(
        "paired_supply",
        supply_group,
        kind="mirror_x",
        attach=supply_mates,
        about=(input_pins.a, input_pins.b),
    )

    d.order(
        "trunks",
        "left_to_right",
        [
            drains.ports[0],
            fn0,
            rows["input"],
            fp.counterpart(fn0),
            drains.ports[1],
            supply,
        ],
    )
    d.order(
        "input_tail",
        "bottom_to_top",
        [input_wire, tail1.spine, integration.spine, rows["vss"]],
    )
    d.order(
        "output_tail",
        "bottom_to_top",
        [high_feed, tail2.spine, drains.upper_collector.spine, rows["vdd_top"]],
    )
    d.order("feedback_tracks", "bottom_to_top", [sw_feed, low_feed, high_feed])
    if between_gates:
        d.order(
            "feedback_spine_lane",
            "left_to_right",
            [upper_gates.a, low_end, lower_gates.a],
        )
    else:
        # Larger pitches or more fingers can close the channel between gates.
        # Both M2 branches then approach from the axis side of their gates.
        d.order("feedback_spine_low", "left_to_right", [low_end, lower_gates.a])
        d.order("feedback_spine_high", "left_to_right", [high_end, upper_gates.a])
    d.order("crossing_tracks", "bottom_to_top", [cross_p, cross_n])
    d.order(
        "input_port_channel",
        "bottom_to_top",
        [rows["precharge"], input_wire, rows["input"]],
    )
    d.order(
        "precharge_channel",
        "bottom_to_top",
        [rows["vdd_bottom"], pc_feed, input_wire],
    )
    d.order(
        "output_lower_channel",
        "bottom_to_top",
        [rows["vss"], drains.lower_feed, sw_feed],
    )
    return d.finish()


@dataclass(frozen=True)
class AuthoredDoubleTail:
    """The authored construction's native geometry, routing and lowering,
    for inspection."""

    native: NativeRows
    routing: Routing
    drawn: DrawnGraph


def draw_authored(p: DoubleTailParams, layout: Layout) -> AuthoredDoubleTail:
    """Place the rows and route them as the authored construction does."""
    native = place_double_tail(layout)
    routing = _routing(layout, native)
    drawn = lower(
        layout, routing.graph(), native.pins, native.objects, native.object_layers
    )
    return AuthoredDoubleTail(native, routing, drawn)


@layout(schematic=double_tail)
def double_tail_authored_layout(p: DoubleTailParams, layout: Layout) -> None:
    """The rows that the pictures route, routed by the authored construction."""
    draw_authored(p, layout)
