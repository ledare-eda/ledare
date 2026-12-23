# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The procedural double tail's layout: the rows that the double tail's
pictures route, and the construction that its pictures were drawn from,
which routes them, the example of routes that depend on the sizes
(decisions/blocks.md, "The double tail's procedural layout is a block of
its own, ..."). It was ported from the authored construction's Python,
to whose graph a parity test held it, byte for byte, until step 8 of
docs/proposals/done/procedural_layouts.md deleted the Python; that proposal's
"The format" quotes it as it stands here.

The rows, top to bottom, about one vertical axis: `vdd_top`, a tap; the
PMOS latch with its tail at the row's ends; the NMOS latch outside its
switches; `vss`, the ground's tap; the input pair with its tail between
its halves; the precharge switches; and `vdd_bottom`, a tap. With the
dummy switches, MD11 stands at latch_p's ends and MD3 and MD4 at the
precharge row's.

One side's routes are drawn and the other side's made as their mirror
image (`image`): the outer m3 trunks of the outputs, the m3 trunks of fn
and fp between the stages, and the spines of the latch's gates, which two
m4 tracks join across the latch, turning between the clkb risers and the
spines. The routes that depend on the sizes choose by the placed rows and
the PDK's rules: the ground's joints, where two rows' straps meet the rail
at one x; each vdd rail's via, beside the outer strap where the rail has
room, else beyond it on an m1 extension; and the feedback's branches,
between the latch's gates where both of their m2 areas fit, else from the
axis side of both."""

dummies = p().dummy_switches != None

# The PDK's rules, which the choices by the sizes read.
r = rules()

def _feed(name, terminals, side, direction):
    """`terminals` collected on an m2 track, fed to a via up to m3.

    The collector stands on `side` of their row, and an m2 feed leaves its
    first or last tap, as `direction` says, for the via, where the caller's
    column joins it.
    """
    collector = collect(name + ".collect", terminals, layer = "m2", side = side)
    column = via(name + ".column", bottom = "m2", top = "m3")
    tap = collector.taps[0] if direction == "left" else collector.taps[-1]
    wire = segment(name + ".feed", tap, column, layer = "m2", direction = direction)
    return collector, column, wire

def _supplies(precharge, input, latch_n, latch_p):
    """Each supply contact's strap to a pin of its own on its tap row's rail.

    But where straps of the two rows beside the ground's rail meet it at one
    x: there they share one pin, a joint, `ground_center` on the axis and
    others off it as the sizes put them (`joints`, by x). Gives the straps
    and the pins, by the row's name.
    """
    joints = {0: route_point("ground_center", source = "vss.rail")}
    straps = {}
    pins = {}
    for row, signal, tap, side in [
        (precharge, net("vdd"), "vdd_bottom", "down"),
        (input, net("vss"), "vss", "up"),
        (latch_n, net("vss"), "vss", "down"),
        (latch_p, net("vdd"), "vdd_top", "up"),
    ]:
        name = row.name
        straps[name] = []
        pins[name] = []
        for i, contact in enumerate(contacts(row, signal)):
            x = contact.rect.cx
            if signal == net("vss") and x in joints:
                at_pin = joints[x]
            else:
                at_pin = route_point("%s.rail%d" % (name, i), source = tap + ".rail")
                if signal == net("vss"):
                    joints[x] = at_pin
            pins[name].append(at_pin)
            strap = segment("%s.supply%d" % (name, i), contact, at_pin, layer = "m1", direction = side)
            straps[name].append(strap)
    return straps, pins

def _mirrored(left, right):
    """Each contact of `left` with its image among `right`'s.

    Each is a list of a net's contacts row by row, `right` of the partner
    net's: the outermost with the outermost, so that a collected drain may
    have several contacts.
    """
    return {a: b for one, other in zip(left, right) for a, b in zip(one, reversed(other))}

def _output_drains(left, right):
    """Outer m3 trunks, each feeding both m4 heights on its side.

    A same-net loop of an m3 trunk outside and an m4 turn inside, outn's the
    image of outp's about the PMOS row's outermost drains. Gives the parts
    that the crossing and the orders take, by name.
    """
    nd, ncol, nf = _feed("outp_n", left[0], "down", "left")
    pd, pcol, pf = _feed("outp_p", left[1], "up", "left")
    tap = via("outp_feedback", bottom = "m3", top = "m4")
    lower = segment("outp_lower", ncol, tap, layer = "m3", direction = "up")
    high = via("outp_high", bottom = "m3", top = "m4")
    middle = segment("outp_middle", tap, high, layer = "m3", direction = "up")
    upper = segment("outp_upper", high, pcol, layer = "m3", direction = "up")
    turn_low = junction("turn_low", layer = "m4")
    turn_high = junction("turn_high", layer = "m4")
    outer_low = segment("outer_low", tap, turn_low, layer = "m4", direction = "right")
    outer_high = segment("outer_high", high, turn_high, layer = "m4", direction = "right")
    turn = segment("turn", turn_low, turn_high, layer = "m4", direction = "up")
    outn = image(
        "outn_drains",
        [nd, nf, pd, pf, lower, middle, upper, outer_low, outer_high, turn],
        kind = "mirror_x",
        attach = _mirrored(left, right),
        about = (left[1][0], right[1][-1]),
    )
    return {
        "crossing_ends": (turn_low, outn.counterpart(turn_high)),
        "lower_feed": nf,
        "outer_taps": (tap, outn.counterpart(high)),
        "ports": (lower, outn.counterpart(lower)),
        "turns": (turn, outn.counterpart(turn)),
        "upper_collector": pd,
        "upper_taps": (pd.taps[0], outn.counterpart(pd.taps[0])),
    }

def _supply(rows, straps, rails, about):
    """Each vdd rail's via, and the m3 trunk between them, vdd's pin.

    The via lands beside the outer strap of the row next to its rail, where
    the rail of `rows`, the placed rows, reaches far enough beyond that
    strap for the via's m1 pad a space from the strap, else beyond the rail
    on an m1 extension: a choice by the sizes. The image of each side's
    parts, the trunk's among them, about `about`, is the other's.
    """
    half_wire = -(-r.width("m1") // (2 * r.grid)) * r.grid
    cut = r.cut_between("m1", "m2")
    pad_width = cut.size_nm + 2 * r.enclosure("m1", cut.name).sides
    if pad_width < r.width("m1"):
        pad_width += 2 * r.grid * -(-(r.width("m1") - pad_width) // (2 * r.grid))
    ends = []
    mates = {}
    parts = []
    for name in ("vdd_bottom", "vdd_top"):
        adjacent = "precharge" if name == "vdd_bottom" else "latch_p"
        outer = straps[adjacent][-1]
        required = outer.start.rect.cx + half_wire + r.drawn_space("m1") + pad_width
        separate = required <= rows.contacts[name + ".rail"].rect.x1
        if separate:
            at_pin = route_point(name + ".contact", source = name + ".rail")
            mates[at_pin] = route_point(name + ".contact.mate", source = name + ".rail")
        else:
            # A narrow rail has no lane beyond its outer diffusion strap:
            # m1 from that joint, lifted outside the native rail.
            at_pin = rails[adjacent][-1]
            mates[at_pin] = rails[adjacent][0]
        landing = via(name + ".landing", bottom = "m1", top = "m2", at = at_pin if separate else None)
        left_to_right(outer, landing, name = name + ".rail_landing")
        if not separate:
            parts.append(segment(name + ".rail_extension", at_pin, landing, layer = "m1", direction = "right"))
        end = via(name + ".column", bottom = "m2", top = "m3")
        parts.extend([landing, end, segment(name + ".feed", landing, end, layer = "m2", direction = "right")])
        ends.append(end)
    trunk = segment("vdd", ends[0], ends[1], layer = "m3", direction = "up")
    image(
        "paired_supply",
        parts + [trunk],
        kind = "mirror_x",
        attach = mates,
        about = about,
    )
    return trunk

def _dummy_clocks(latch_p, precharge, hub, clkb_landings):
    """The dummy switches' clocks.

    clk from `hub`, its via on the axis, out on m4 to an m3 riser up to each
    of MD11's gates; clkb from each M11 gate's landing (`clkb_landings`)
    down m3 to an m2 jog under the latch's gates, and from it down m3 to
    MD3's or MD4's gate. Gives their parts, left side first, by name.
    """
    md11 = gate(latch_p, net("clk"))
    md3 = gate(precharge, net("clkb"))
    clk = []
    for i, contact in enumerate(md11):
        landing = access("clk_access%d" % i, contact, layer = "m3", side = "down").landing
        foot = via("clk_foot%d" % i, bottom = "m3", top = "m4")
        riser = segment("clk_rise%d" % i, landing, foot, layer = "m3", direction = "down")
        ends = (foot, hub) if i == 0 else (hub, foot)
        arm = segment("clk_arm%d" % i, ends[0], ends[1], layer = "m4", direction = "right")
        clk.append((landing, riser, arm))
    falls = []
    for i, (landing, contact) in enumerate(zip(clkb_landings, md3)):
        drop = via("clkb_drop%d" % i, bottom = "m2", top = "m3")
        segment("clkb_down%d" % i, landing, drop, layer = "m3", direction = "down")
        turn = via("clkb_turn%d" % i, bottom = "m2", top = "m3")
        ends = (drop, turn) if i == 0 else (turn, drop)
        jog = segment("clkb_jog%d" % i, ends[0], ends[1], layer = "m2", direction = "right")
        dummy = access("clkb_dummy%d" % i, contact, layer = "m3", side = "up").landing
        fall = segment("clkb_fall%d" % i, turn, dummy, layer = "m3", direction = "down")
        falls.append((drop, turn, jog, fall, dummy))
    return {
        "clk_arms": [c[2] for c in clk],
        "clk_landings": [c[0] for c in clk],
        "clk_risers": [c[1] for c in clk],
        "clkb_drops": [c[0] for c in falls],
        "clkb_falls": [c[3] for c in falls],
        "clkb_jogs": [c[2] for c in falls],
        "clkb_landings": [c[4] for c in falls],
        "clkb_turns": [c[1] for c in falls],
    }

def _dummy_orders(vss, input, precharge, clocks, stage_tracks, low_feed, input_wire):
    """Where the dummy switches' clocks stand, of `clocks`, `_dummy_clocks`'.

    clkb's jog between the ground's tap row `vss` and the input row, above the
    stages' tracks `stage_tracks`; MD11's clk landings among the latch's
    gates, above the feedback's `low_feed`; under the input row, the clk
    arms above the precharge row and MD3's and MD4's clkb landings above
    them, below the inputs' track `input_wire`; and left to right, each clk
    riser beside its side's clkb columns.
    """
    for i in (0, 1):
        for name, piece in (
            ("drop", clocks["clkb_drops"][i]),
            ("turn", clocks["clkb_turns"][i]),
            ("jog", clocks["clkb_jogs"][i]),
        ):
            top_to_bottom(bound(vss), piece, bound(input), name = "clkb_%s_track%d" % (name, i))
            top_to_bottom(piece, stage_tracks[i], name = "clkb_%s_above%d" % (name, i))
        top_to_bottom(clocks["clk_landings"][i], low_feed, name = "clk_landing%d" % i)
        top_to_bottom(
            input_wire,
            clocks["clkb_landings"][i],
            clocks["clk_arms"][i],
            bound(precharge),
            name = "dummy_channel%d" % i,
        )
        lane = [clocks["clk_risers"][i], clocks["clkb_falls"][i]]
        lane = lane if i == 0 else lane[::-1]
        left_to_right(lane[0], lane[1], name = "dummy_lane%d" % i)

def _one_gate(name, row, signal):
    """The one gate strap of `signal` on `row`, which the construction joins.

    A row that places more, as more fingers of the precharge switches do,
    is refused, the selection named `name`, with the count that it found.
    """
    found = gate(row, signal)
    if len(found) != 1:
        fail("%s: expected one contact, the gate strap of %s on %s, but the rows place %d" % (name, signal.name, row.name, len(found)))
    return found[0]

def layout():
    """The rows, placed, and their routes: one side's drawn and the other's its image.

    Returns:
      The authored physical interface for the procedural double-tail comparator.
    """
    vdd_top = rail("vdd_top", net("vdd"))
    latch_p = row("latch_p", "MD11 M11 M9 | M10 M11 MD11" if dummies else "M11 M9 | M10 M11", sd = "up")
    latch_n = row("latch_n", "M7 M5 | M6 M8", sd = "down")
    vss = rail("vss", net("vss"))
    input = row("input", "M1 M0 | M0 M2", sd = "up")
    precharge_row = row("precharge", "MD3 ~ M3 | M4 ~ MD4" if dummies else "M3 | M4", sd = "down")
    vdd_bottom = rail("vdd_bottom", net("vdd"))
    rows = place_rows([
        vdd_top,
        latch_p,
        latch_n,
        vss,
        input,
        precharge_row,
        vdd_bottom,
    ])

    straps, rails = _supplies(precharge_row, input, latch_n, latch_p)

    tail1 = collect("tail1", contacts(input, net("tail1")), layer = "m2", side = "up")
    tail2 = collect("tail2", contacts(latch_p, net("tail2")), layer = "m2", side = "up")
    clk_low = _one_gate("clk_precharge", precharge_row, net("clk"))
    clk_high = _one_gate("clk_input", input, net("clk"))
    clk_hub = None
    if dummies:
        # A via on the axis between the two stages' clk gates, from which m4
        # reaches out to the risers to MD11's gates.
        clk_hub = via("clk_hub", bottom = "m1", top = "m4")
        segment("clk_lower", clk_low, clk_hub, layer = "m1", direction = "up")
        clk = segment("clk", clk_hub, clk_high, layer = "m1", direction = "up")
    else:
        clk = segment("clk", clk_low, clk_high, layer = "m1", direction = "up")

    inputs = matched_nets(net("inp"))
    [inp_gate] = gate(input, inputs.a)
    [inn_gate] = gate(input, inputs.b)
    input_left = access("input_left", inp_gate, layer = "m2", side = "down")
    input_tip = junction("input_tip", layer = "m2")
    input_wire = segment("input_wire", input_tip, input_left.landing, layer = "m2", direction = "right")
    input_right = image(
        "input_right",
        [input_left, input_wire],
        kind = "mirror_x",
        attach = {inp_gate: inn_gate},
        about = (inp_gate, inn_gate),
    )

    # Each integrating node branches to the precharge, input pair and latch
    # switch.
    stages = matched_nets(net("fn"))
    stage_rows = [(precharge_row, contacts), (input, contacts), (latch_n, gate)]
    left = [word(stage, stages.a) for stage, word in stage_rows]
    right = [word(stage, stages.b) for stage, word in stage_rows]
    precharge, pc, pc_feed = _feed("fn_precharge", left[0], "down", "left")
    integration, pair, pair_feed = _feed("fn_input", left[1], "up", "left")
    switch, sw, sw_feed = _feed("fn_switch", left[2], "up", "left")
    fn0 = segment("fn_lower", pc, pair, layer = "m3", direction = "up")
    fn1 = segment("fn_upper", pair, sw, layer = "m3", direction = "up")
    fp = image(
        "fp_group",
        [precharge, pc_feed, integration, pair_feed, switch, sw_feed, fn0, fn1],
        kind = "mirror_x",
        attach = _mirrored(left, right),
        about = (left[0][0], right[0][-1]),
    )

    # The output drains' reflected collectors and outer m3 trunks.
    drains = _output_drains(
        [contacts(latch, net("outp")) for latch in (latch_n, latch_p)],
        [contacts(latch, net("outn")) for latch in (latch_n, latch_p)],
    )

    outputs = matched_nets(net("outp"))
    [lower_a] = gate(latch_n, outputs.a)
    [lower_b] = gate(latch_n, outputs.b)
    [upper_a] = gate(latch_p, outputs.a)
    [upper_b] = gate(latch_p, outputs.b)
    low = access("feedback_low", lower_a, layer = "m2", side = "up")
    high = access("feedback_high", upper_a, layer = "m2", side = "down")
    low_end = junction("feedback_low_end", layer = "m3")
    low_lift = via("feedback_low_lift", bottom = "m2", top = "m3", at = low_end)
    high_end = junction("feedback_high_end", layer = "m3")
    high_lift = via("feedback_high_lift", bottom = "m2", top = "m3", at = high_end)

    # The branches leave the gates between them where the lane between the
    # lower and the upper gate holds both, each as long as m2's area asks
    # beyond its via, else from the axis side of both: a choice by the sizes.
    feed_width = -(-r.width("m2") // (2 * r.grid)) * 2 * r.grid
    feed_length = r.snap_up(max(r.grid, -(-r.area("m2") // feed_width) - feed_width))
    between_gates = lower_a.rect.cx - upper_a.rect.cx >= 2 * feed_length
    low_feed = segment("feedback_low_feed", low_lift, low.landing, layer = "m2", direction = "right")
    high_feed = segment(
        "feedback_high_feed",
        high.landing if between_gates else high_lift,
        high_lift if between_gates else high.landing,
        layer = "m2",
        direction = "right",
    )
    spine = segment("feedback_spine", low_end, high_end, layer = "m3", direction = "up")
    gate_n = image(
        "outn_gates",
        [low, high, low_feed, high_feed, spine],
        kind = "mirror_x",
        attach = {lower_a: lower_b, upper_a: upper_b},
        about = (lower_a, lower_b),
    )
    gate_p_cross = via("gate_p_cross", bottom = "m3", top = "m4", at = low_end)
    gate_n_cross = via("gate_n_cross", bottom = "m3", top = "m4", at = gate_n.counterpart(high_end))
    cross_p = segment(
        "cross_p",
        drains["crossing_ends"][0],
        gate_p_cross,
        layer = "m4",
        direction = "right",
    )
    cross_n = segment(
        "cross_n",
        gate_n_cross,
        drains["crossing_ends"][1],
        layer = "m4",
        direction = "right",
    )
    left_to_right(
        drains["outer_taps"][0],
        drains["turns"][0],
        gate_n_cross,
        gate_p_cross,
        drains["turns"][1],
        drains["outer_taps"][1],
        name = "central_turns",
    )

    # The two complementary clock gates join above the PMOS row, leaving the
    # feedback's channel to the differential signals.
    clock_ends = []
    clock_landings = []
    for i, contact in enumerate(gate(latch_p, net("clkb"))):
        landing = access("clkb_access%d" % i, contact, layer = "m3", side = "down").landing
        clock_landings.append(landing)
        top_to_bottom(landing, low_feed, name = "clkb_access_order%d" % i)

        # Both clkb gates leave the gate side, tail2 the other: their vias'
        # pads apart too, for wider PMOS rows.
        for j, supply_tap in enumerate(tail2.taps):
            top_to_bottom(supply_tap, landing, name = "clkb_tail2_order%d_%d" % (i, j))
        if i == 0:
            left_to_right(landing, gate_n.counterpart(high_lift), name = "clkb_access_lane0")
        else:
            left_to_right(high_lift, landing, name = "clkb_access_lane%d" % i)
        end = junction("clkb_top%d" % i, layer = "m3")
        segment("clkb_rise%d" % i, landing, end, layer = "m3", direction = "up")
        if i == 0:
            left_to_right(end, drains["turns"][0], name = "turn_clock_lane0")
        else:
            left_to_right(drains["turns"][1], end, name = "turn_clock_lane%d" % i)
        clock_ends.append(end)
    clkb = segment("clkb", clock_ends[0], clock_ends[1], layer = "m3", direction = "right")
    top_to_bottom(clkb, bound(latch_p), name = "clkb_above_pmos")
    clocks = _dummy_clocks(latch_p, precharge_row, clk_hub, clock_landings) if dummies else None

    supply = _supply(rows, straps, rails, (inp_gate, inn_gate))

    # Where the routes stand against each other and the rows, left to right and
    # from the top down.
    left_to_right(
        drains["ports"][0],
        fn0,
        bound(input),
        fp.counterpart(fn0),
        drains["ports"][1],
        supply,
        name = "trunks",
    )
    top_to_bottom(bound(vss), integration.spine, tail1.spine, input_wire, name = "input_tail")
    top_to_bottom(
        bound(vdd_top),
        drains["upper_collector"].spine,
        tail2.spine,
        high_feed,
        name = "output_tail",
    )

    # The spines' order leaves tail2's vias' pads beside the outputs' first
    # taps, whose feeds leave them: state it of the vias too.
    for j, supply_tap in enumerate(tail2.taps):
        for k, upper in enumerate(drains["upper_taps"]):
            top_to_bottom(upper, supply_tap, name = "tail2_below_output_tap%d_%d" % (j, k))
    top_to_bottom(high_feed, low_feed, sw_feed, name = "feedback_tracks")
    if between_gates:
        left_to_right(upper_a, low_end, lower_a, name = "feedback_spine_lane")
    else:
        # Larger pitches or more fingers can close the channel between the
        # gates: both m2 branches then approach from the axis side of theirs.
        left_to_right(low_end, lower_a, name = "feedback_spine_low")
        left_to_right(high_end, upper_a, name = "feedback_spine_high")
    top_to_bottom(cross_n, cross_p, name = "crossing_tracks")
    top_to_bottom(bound(input), input_wire, bound(precharge_row), name = "input_port_channel")
    top_to_bottom(input_wire, pc_feed, bound(vdd_bottom), name = "precharge_channel")
    top_to_bottom(sw_feed, drains["lower_feed"], bound(vss), name = "output_lower_channel")
    if dummies:
        _dummy_orders(
            vss,
            input,
            precharge_row,
            clocks,
            (integration.spine, fp.counterpart(integration).spine),
            low_feed,
            input_wire,
        )
        top_to_bottom(bound(input), clk_hub, bound(precharge_row), name = "clk_hub_channel")

        # Above the precharge's inner fn and fp taps, so that the hub's second
        # cuts are proven apart from them.
        for i, tap in enumerate((precharge.taps[-1], fp.counterpart(precharge).taps[-1])):
            top_to_bottom(clk_hub, tap, name = "clk_hub_above%d" % i)
        for i, (outer, inner) in enumerate(((fn0, fn1), (fp.counterpart(fn0), fp.counterpart(fn1)))):
            riser = clocks["clk_risers"][i]
            for trunk in (outer, inner):
                ends = (trunk, riser) if i == 0 else (riser, trunk)
                left_to_right(ends[0], ends[1], name = "clk_riser_lane%d_%s" % (i, trunk.name))

    return interface(
        exports = [
            expose(port(inputs.a), input_wire),
            expose(port(inputs.b), input_right.counterpart(input_wire)),
            expose(port("clk"), clk),
            expose(port("clkb"), clkb),
            expose(port(outputs.a), drains["ports"][0]),
            expose(port(outputs.b), drains["ports"][1]),
            expose(port("vdd"), supply),
            expose(port("vss"), straps["input"][0]),
        ],
    )
