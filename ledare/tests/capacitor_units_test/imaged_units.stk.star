# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Symmetric pairs of MIM capacitors drawn from two rows of capacitor units
paired by `place_rows(..., images = ...)` (capacitor pairs step 2), straddling
a substrate tie to vss at equal distances (`alike`), with symmetric wiring
(`image` and `correspondence`) holding parasitic symmetry on both PDKs.

- `pair_imaged_single` (`C1` over `C2`, `"mirror_y"`): pure `mirror_y` routing
  with `bn` to the top edge, `bp` to the bottom edge, `top` on the left, and
  `vss` continuing the tie rail right along the midline.
- `pair_imaged` (`C1 C2` over `C2 C1`, `"mirror_y"`): four symmetric columns
  (`bn` outer-left and inner-right; `bp` inner-left and outer-right) joined by
  half-turn symmetric top and bottom bridge pairs (`mirror_x` channels/columns,
  `mirror_y` channel heights, `half_turn` bridges).
- `pair_half_turn` (`C1 C2` over `C1 C2`, `"half_turn"`): `bn` on the left and
  `bp` on the right in both rows, right side made as the exact `half_turn`
  image of the left side with symmetric `top` and `vss` columns on both sides.

All three are straddling-tie capacitor pairs; `pair_imaged_single` and
`pair_half_turn` call `mirrored_fill()` to mirror their fill across the drawn
box's middle row as well as across `x = 0` (inside the symmetric band
`[-half, +half]`, so also invariant there under a half turn about the centre).
`pair_imaged` leaves `mirrored_fill()` unset because measuring it on `sky130A`
slightly widened `C(bn, vss)`/`C(bp, vss)` asymmetry (`0.0580x` limit with 72
squares vs `0.0547x` limit with 64 squares without it).
"""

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

def _route_imaged_single(upper, tie, lower):
    """`upper` (`C1`, legs up) and `lower` (`C2`, legs down) under `mirror_y`."""
    [u_top] = contacts(upper, net("top"))
    [l_top] = contacts(lower, net("top"))
    [u_foot] = contacts(upper, net("bn"))
    [l_foot] = contacts(lower, net("bp"))

    # Upper half: bn right and up to the top edge, top left and up to the top edge.
    u_via = via("upper.bn.via", bottom = plate, top = above_plate)
    u_stub = segment("upper.bn.stub", u_foot, u_via, layer = plate, direction = "up")
    bn_drop = via("bn.drop", bottom = column, top = above_plate)
    bn_track = segment("bn.track", u_via, bn_drop, layer = above_plate, direction = "right")
    bn_col = segment(
        "bn.col",
        bn_drop,
        boundary("bn.top", layer = column, side = "top"),
        layer = column,
        direction = "up",
    )

    top_u_drop = via("upper.top.drop", bottom = column, top = above_plate)
    top_u_run = segment("upper.top.run", top_u_drop, u_top, layer = above_plate, direction = "right")
    top_u_col = segment(
        "top.col.upper",
        top_u_drop,
        boundary("top.top", layer = column, side = "top"),
        layer = column,
        direction = "up",
    )

    lower_side = image(
        "lower_side",
        [u_via, u_stub, bn_drop, bn_track, bn_col, top_u_drop, top_u_run, top_u_col],
        kind = "mirror_y",
        attach = {u_foot: l_foot, u_top: l_top},
        about = (u_top, l_top),
    )

    top_l_drop = lower_side.counterpart(top_u_drop)
    top_mid = segment("top.col.mid", top_l_drop, top_u_drop, layer = column, direction = "up")

    vss_end = route_point("tie.right", source = "tie.rail")
    vss_rail = segment(
        "vss.rail",
        vss_end,
        boundary("vss.right", layer = "m1", side = "right"),
        layer = "m1",
        direction = "right",
        continues = True,
    )

    top_to_bottom(bn_track, bound(upper), name = "upper.bn.held")
    top_to_bottom(bound(lower), lower_side.counterpart(bn_track), name = "lower.bp.held")
    left_to_right(top_mid, bound(upper), bn_col, name = "upper.cols")
    left_to_right(top_mid, bound(lower), lower_side.counterpart(bn_col), name = "lower.cols")
    left_to_right(top_mid, bound(tie), bn_col, name = "tie.cols")
    return interface(
        exports = [
            expose(port("bn"), bn_col),
            expose(port("bp"), lower_side.counterpart(bn_col)),
            expose(port("top"), run(top_mid)),
            expose(port("vss"), vss_rail),
        ],
    )

def _route_imaged_quad(upper, tie, lower):
    """`upper` (`C1 C2`, legs up) and `lower` (`C2 C1`, legs down) under `mirror_y`."""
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
            expose(port("bn"), run(bn_left_mid)),
            expose(port("bp"), run(bp_right_mid)),
            expose(port("top"), sites = {"left": run(top_segs[-1]), "right": run(side.counterpart(top_segs[-1]))}),
            expose(port("vss"), sites = {"left": run(vss_segs[-1]), "right": run(side.counterpart(vss_segs[-1]))}),
        ],
        requires_from_parent = [
            connect(port("top"), any_of = ["left", "right"]),
            connect(port("vss"), any_of = ["left", "right"]),
        ],
    )

def _route_half_turn(upper, tie, lower):
    """`upper` (`C1 C2`, legs up) and `lower` (`C1 C2`, legs down) under `half_turn`."""
    upper_top = _join_top(upper)
    lower_top = _join_top(lower)
    [u_bn] = contacts(upper, net("bn"))
    [u_bp] = contacts(upper, net("bp"))
    [l_bn] = contacts(lower, net("bn"))
    [l_bp] = contacts(lower, net("bp"))

    bn_u_drop = via("upper.bn.drop", bottom = column, top = above_plate)
    bn_l_drop = via("lower.bn.drop", bottom = column, top = above_plate)
    bn_u_via, bn_u_stub, bn_u_track = _foot_branch("upper.bn", u_bn, bn_u_drop, "up")
    bn_l_via, bn_l_stub, bn_l_track = _foot_branch("lower.bn", l_bn, bn_l_drop, "down")
    bn_segs, _, _ = _column_segments("bn.col", [bn_l_drop, bn_u_drop])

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
        bn_l_drop,
        bn_u_via,
        bn_u_stub,
        bn_u_track,
        bn_l_via,
        bn_l_stub,
        bn_l_track,
        top_u_drop,
        top_l_drop,
        top_u_run,
        top_l_run,
        vss_drop,
        vss_rail,
    ] + bn_segs + top_segs + vss_segs

    side = image(
        "right",
        made,
        kind = "half_turn",
        attach = {
            u_bn: l_bp,
            l_bn: u_bp,
            upper_top[0]: lower_top[-1],
            lower_top[0]: upper_top[-1],
            vss_left: vss_right,
        },
        about = (upper_top[0], lower_top[-1]),
    )

    correspondence(
        "bn_y",
        [(bn_u_via, bn_l_via)],
        kind = "mirror_y",
        about = (upper_top[0], lower_top[0]),
    )

    # Under half_turn, bn's upper track mirrors to bp's lower track and vice versa.
    top_to_bottom(bn_u_track, bound(upper), name = "upper.bn.held")
    top_to_bottom(side.counterpart(bn_l_track), bound(upper), name = "upper.bp.held")
    top_to_bottom(bound(lower), bn_l_track, name = "lower.bn.held")
    top_to_bottom(bound(lower), side.counterpart(bn_u_track), name = "lower.bp.held")

    for row in (upper, tie, lower):
        left_to_right(
            vss_segs[0],
            top_segs[1],
            bn_segs[1],
            bound(row),
            name = "left." + row.name,
        )
        left_to_right(
            bound(row),
            side.counterpart(bn_segs[1]),
            side.counterpart(top_segs[1]),
            side.counterpart(vss_segs[0]),
            name = "right." + row.name,
        )
    return interface(
        exports = [
            expose(port("bn"), run(bn_segs[1])),
            expose(port("bp"), run(side.counterpart(bn_segs[1]))),
            expose(port("top"), sites = {"left": run(top_segs[1]), "right": run(side.counterpart(top_segs[1]))}),
            expose(port("vss"), sites = {"left": run(vss_segs[0]), "right": run(side.counterpart(vss_segs[0]))}),
        ],
        requires_from_parent = [
            connect(port("top"), any_of = ["left", "right"]),
            connect(port("vss"), any_of = ["left", "right"]),
        ],
    )

def layout():
    """Two rows of capacitor units paired by `images`, straddling `tie`.

    Returns:
      The authored physical interface.
    """
    upper_legs = p().upper_legs or "up"
    lower_legs = p().lower_legs or "down"
    upper = capacitor_units("upper", p().upper, legs = upper_legs)
    lower = capacitor_units("lower", p().lower, legs = lower_legs)
    exclude_fill(
        upper,
        lower,
        why = "the paired rows' units' fill exclusions, merged over both rows (DE.4)",
    )
    images = [(upper, lower)] if p().images == "mirror_y" else [(upper, lower, p().images)]
    tie = rail("tie", net("vss"))
    place_rows([upper, tie, lower], images = images)

    alike(
        [(upper, tie), (tie, lower)],
        why = "the image rows stand at equal distances from the substrate tie",
    )

    if p().images == "half_turn":
        # Ask for fill mirrored across the drawn box's middle row as well as
        # across x = 0 (invariant under mirror_x, mirror_y, and a half turn
        # inside the symmetric band, and across the middle row beyond it).
        mirrored_fill()
        return _route_half_turn(upper, tie, lower)
    elif len(p().upper.split()) == 1:
        mirrored_fill()
        return _route_imaged_single(upper, tie, lower)
    else:
        # `mirrored_fill()` is omitted here: measured on sky130A, it slightly
        # widened C(bn, vss)/C(bp, vss) asymmetry (0.0580x limit with 72 squares
        # vs 0.0547x limit with 64 squares without it).
        return _route_imaged_quad(upper, tie, lower)
