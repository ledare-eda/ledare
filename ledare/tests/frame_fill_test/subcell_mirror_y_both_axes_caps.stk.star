# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A subcell whose capacitor pair is mirrored both left to right (`C1 | C2`
over `C2 | C1`) and top to bottom (`mirrored_fill()` with
`images = [(upper, lower)]`), placed by the parent's `left` frame beside an
unmirrored `side` frame (proposals/done/frame_fill.md, step 9). Keeping vertical
(`Part.left_to_right_devices`) and horizontal (`Part.top_to_bottom_devices`)
pair evidence apart ensures the parent's `left` strip keeps both `axis_x` and
`twice_axis_y`."""

plate = "m4" if pdk() == "gf180mcuD" else "m3"
above_plate = "m5" if pdk() == "gf180mcuD" else "m4"
column = "m3"

def _join_top(row):
    """Join `row`'s top plates across the row on `above_plate`."""
    pads = contacts(row, net("top"))
    for k in range(len(pads) - 1):
        segment(
            "%s.top.%d" % (row.name, k),
            pads[k],
            pads[k + 1],
            layer = above_plate,
            direction = "right",
        )
    return pads

def _column_segments(prefix, stops):
    """Vertical segments on `column` from bottom edge through `stops` to top edge."""
    bot = boundary(prefix + ".bottom", layer = column, side = "bottom")
    top = boundary(prefix + ".top", layer = column, side = "top")
    points = [bot] + stops + [top]
    segs = []
    for k in range(len(points) - 1):
        segs.append(
            segment(
                "%s.%d" % (prefix, k),
                points[k],
                points[k + 1],
                layer = column,
                direction = "up",
            ),
        )
    return segs, bot, top

def _foot_branch(name, foot, drop, direction):
    """Stub from `foot` on `plate` to a via, then left to `drop` on `above_plate`."""
    landing = via(name + ".via", bottom = plate, top = above_plate)
    stub = segment(name + ".stub", foot, landing, layer = plate, direction = direction)
    track = segment(name + ".track", drop, landing, layer = above_plate, direction = "right")
    return landing, stub, track

def _route_imaged_quad(upper, tie, lower):
    """`upper` (`C1 | C2`, legs up) and `lower` (`C2 | C1`, legs down) under `mirror_y`."""
    upper_top = _join_top(upper)
    lower_top = _join_top(lower)
    [u_bn] = contacts(upper, net("bn"))
    [u_bp] = contacts(upper, net("bp"))
    [l_bn] = contacts(lower, net("bn"))
    [l_bp] = contacts(lower, net("bp"))

    bn_u_drop = via("upper.bn.drop", bottom = column, top = above_plate)
    bp_l_drop = via("lower.bp.drop", bottom = column, top = above_plate)
    u_via, u_stub, u_track = _foot_branch("upper.left", u_bn, bn_u_drop, "up")
    l_via, l_stub, l_track = _foot_branch("lower.left", l_bp, bp_l_drop, "down")

    top_u_drop = via("upper.top.drop", bottom = column, top = above_plate)
    top_l_drop = via("lower.top.drop", bottom = column, top = above_plate)
    top_u_run = segment("upper.top.run", top_u_drop, upper_top[0], layer = above_plate, direction = "right")
    top_l_run = segment("lower.top.run", top_l_drop, lower_top[0], layer = above_plate, direction = "right")
    top_segs, _, _ = _column_segments("top.col", [top_l_drop, top_u_drop])

    vss_left = route_point("tie.left", source = "tie.rail")
    vss_right = route_point("tie.right", source = "tie.rail")
    vss_drop = via("vss.drop", bottom = "m1", top = column)
    vss_rail = segment("vss.rail", vss_left, vss_drop, layer = "m1", direction = "left", continues = True)
    vss_segs, _, _ = _column_segments("vss.col", [vss_drop])

    made = [
        bn_u_drop,
        bp_l_drop,
        u_via,
        u_stub,
        u_track,
        l_via,
        l_stub,
        l_track,
        top_u_drop,
        top_l_drop,
        top_u_run,
        top_l_run,
        vss_drop,
        vss_rail,
    ] + top_segs + vss_segs

    side = image(
        "right",
        made,
        kind = "mirror_x",
        attach = {
            u_bn: u_bp,
            l_bp: l_bn,
            upper_top[0]: upper_top[-1],
            lower_top[0]: lower_top[-1],
            vss_left: vss_right,
        },
        about = (upper_top[0], upper_top[-1]),
    )

    bp_u_drop_r = side.counterpart(bn_u_drop)
    bn_l_drop_r = side.counterpart(bp_l_drop)

    # Top and bottom bridge pairs joining left and right columns of bn and bp.
    bn_top_br_l = via("bn.top_bridge.left", bottom = column, top = above_plate)
    bn_top_br_r = via("bn.top_bridge.right", bottom = column, top = above_plate)
    bn_top_br = segment("bn.top_bridge", bn_top_br_l, bn_top_br_r, layer = above_plate, direction = "right")

    bp_top_br_l = via("bp.top_bridge.left", bottom = column, top = above_plate)
    bp_top_br_r = via("bp.top_bridge.right", bottom = column, top = above_plate)
    bp_top_br = segment("bp.top_bridge", bp_top_br_l, bp_top_br_r, layer = above_plate, direction = "right")

    bp_bot_br_l = via("bp.bot_bridge.left", bottom = column, top = above_plate)
    bp_bot_br_r = via("bp.bot_bridge.right", bottom = column, top = above_plate)
    bp_bot_br = segment("bp.bot_bridge", bp_bot_br_l, bp_bot_br_r, layer = above_plate, direction = "right")

    bn_bot_br_l = via("bn.bot_bridge.left", bottom = column, top = above_plate)
    bn_bot_br_r = via("bn.bot_bridge.right", bottom = column, top = above_plate)
    bn_bot_br = segment("bn.bot_bridge", bn_bot_br_l, bn_bot_br_r, layer = above_plate, direction = "right")

    # Outer columns (bn_left, bp_right) run bottom edge to top edge (exported pins).
    bn_bot_edge = boundary("bn.col.bottom", layer = column, side = "bottom")
    bn_top_edge = boundary("bn.col.top", layer = column, side = "top")
    bp_bot_edge = boundary("bp.col.bottom", layer = column, side = "bottom")
    bp_top_edge = boundary("bp.col.top", layer = column, side = "top")

    segment("bn.left.bot", bn_bot_edge, bn_bot_br_l, layer = column, direction = "up")
    bn_left_mid = segment("bn.left.mid", bn_bot_br_l, bn_u_drop, layer = column, direction = "up")
    bn_left_top = segment("bn.left.top", bn_u_drop, bn_top_br_l, layer = column, direction = "up")
    segment("bn.left.end", bn_top_br_l, bn_top_edge, layer = column, direction = "up")

    segment("bp.right.bot", bp_bot_edge, bp_bot_br_r, layer = column, direction = "up")
    bp_right_mid = segment("bp.right.mid", bp_bot_br_r, bp_u_drop_r, layer = column, direction = "up")
    bp_right_top = segment("bp.right.top", bp_u_drop_r, bp_top_br_r, layer = column, direction = "up")
    segment("bp.right.end", bp_top_br_r, bp_top_edge, layer = column, direction = "up")

    # Inner columns (bp_left, bn_right) run between their bottom and top bridges.
    bp_left_bot = segment("bp.left.bot", bp_bot_br_l, bp_l_drop, layer = column, direction = "up")
    bp_left_mid = segment("bp.left.mid", bp_l_drop, bp_top_br_l, layer = column, direction = "up")
    bn_right_bot = segment("bn.right.bot", bn_bot_br_r, bn_l_drop_r, layer = column, direction = "up")
    bn_right_mid = segment("bn.right.mid", bn_l_drop_r, bn_top_br_r, layer = column, direction = "up")

    correspondence(
        "channels_y",
        [(u_via, l_via)],
        kind = "mirror_y",
        about = (upper_top[0], lower_top[0]),
    )
    correspondence(
        "bridges_turn",
        [
            (bn_top_br_l, bp_bot_br_r),
            (bn_top_br_r, bp_bot_br_l),
            (bp_top_br_l, bn_bot_br_r),
            (bp_top_br_r, bn_bot_br_l),
            (bn_top_edge, bp_bot_edge),
            (bn_bot_edge, bp_top_edge),
        ],
        kind = "half_turn",
        about = (upper_top[0], lower_top[-1]),
    )

    top_to_bottom(u_track, bound(upper), name = "u.l.held")
    top_to_bottom(side.counterpart(u_track), bound(upper), name = "u.r.held")
    top_to_bottom(bound(lower), l_track, name = "l.l.held")
    top_to_bottom(bound(lower), side.counterpart(l_track), name = "l.r.held")
    top_to_bottom(bp_top_br, bn_top_br, u_track, bound(upper), name = "upper.left.channel")
    top_to_bottom(bp_top_br, bn_top_br, side.counterpart(u_track), bound(upper), name = "upper.right.channel")
    top_to_bottom(bound(lower), l_track, bp_bot_br, bn_bot_br, name = "lower.left.channel")
    top_to_bottom(bound(lower), side.counterpart(l_track), bp_bot_br, bn_bot_br, name = "lower.right.channel")

    for row in (upper, tie, lower):
        left_to_right(
            vss_segs[0],
            top_segs[0],
            bn_left_mid,
            bp_left_mid,
            bound(row),
            name = "left." + row.name,
        )
        left_to_right(
            bound(row),
            bn_right_mid,
            bp_right_mid,
            side.counterpart(top_segs[0]),
            side.counterpart(vss_segs[0]),
            name = "right." + row.name,
        )
    left_to_right(bn_left_top, bp_left_mid, name = "left.top.cols")
    left_to_right(bn_left_mid, bp_left_bot, name = "left.bot.cols")
    left_to_right(bn_right_mid, bp_right_top, name = "right.top.cols")
    left_to_right(bn_right_bot, bp_right_mid, name = "right.bot.cols")
    return interface(
        exports = [
            expose(net("bn"), run(bn_left_mid)),
            expose(net("bp"), run(bp_right_mid)),
            expose(
                net("top"),
                sites = {
                    "left": run(top_segs[-1]),
                    "right": run(side.counterpart(top_segs[-1])),
                },
            ),
            expose(
                net("vss"),
                sites = {
                    "left": run(vss_segs[-1]),
                    "right": run(side.counterpart(vss_segs[-1])),
                },
            ),
        ],
    )

def caps():
    """C1 and C2 mirrored both left to right (`|`) and top to bottom (`images`).

    Returns:
      The authored physical interface.
    """
    mirrored_fill()
    upper = capacitor_units("upper", "C1 | C2", legs = "up")
    lower = capacitor_units("lower", "C2 | C1", legs = "down")
    exclude_fill(upper, lower, why = "the paired rows share a fill exclusion")
    tie = rail("tie", net("vss"))
    place_rows([upper, tie, lower], images = [(upper, lower)])
    alike([(upper, tie), (tie, lower)], why = "symmetry")
    return _route_imaged_quad(upper, tie, lower)

def layout():
    """Places the dual-axis capacitor subcell frame beside an unmirrored neighbour frame.

    Returns:
      The authored physical interface.
    """
    stage = cell("stage", subcell(caps))
    left = frame(
        "left",
        [stage],
        mirrored_fill = True,
        axis = stage,
    )
    cb = capacitors("cb", "CB", contacts = "right")
    side = frame(
        "side",
        [
            cb,
        ],
    )
    place_rows([left, side], gaps = [least_gap(left, side, 6000)], align = "bottom")
    top_pins = contacts(stage, net("top"))
    vss_pins = contacts(stage, net("vss"))
    return interface(
        exports = [
            expose(port("top"), sites = {"left": top_pins[0], "right": top_pins[1]}),
            expose(port("bn"), contacts(stage, net("bn"))[0]),
            expose(port("bp"), contacts(stage, net("bp"))[0]),
            expose(port("cb_a"), contacts(cb, net("cb_a"))[0]),
            expose(port("cb_b"), contacts(cb, net("cb_b"))[0]),
            expose(port("vss"), sites = {"left": vss_pins[0], "right": vss_pins[1]}),
        ],
        requires_from_parent = [
            connect(port("top"), any_of = ["left", "right"]),
            connect(port("vss"), any_of = ["left", "right"]),
        ],
    )
